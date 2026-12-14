package com.atullal.mycel.nativeapp;

import android.annotation.SuppressLint;
import android.bluetooth.*;
import android.bluetooth.le.*;
import android.content.*;
import android.os.*;

import org.json.JSONObject;

import java.io.*;
import java.util.*;
import java.util.concurrent.atomic.AtomicBoolean;

/**
 * Android radio adapter for the shared Mycel BLE state machine. Called only after explicit opt-in.
 */
@SuppressLint("MissingPermission")
final class NativeBle {
    private static final UUID SERVICE = UUID.fromString("8E12485D-50ED-4B8D-A6F0-276C27F29CB6"),
            INFO = UUID.fromString("CDCCEDAE-E668-4342-8B67-80BE49E7ED5B");
    private static final int MAX_PEERS = 40, MAX_CHANNELS = 8, MAX_OPENING = 4;
    private final Context context;
    private static HandlerThread thread;
    private static final java.util.concurrent.atomic.AtomicLong channelIds =
            new java.util.concurrent.atomic.AtomicLong(1);
    private final java.util.concurrent.Semaphore accepting =
            new java.util.concurrent.Semaphore(MAX_CHANNELS);
    private Handler radio;
    private BluetoothManager manager;
    private BluetoothAdapter adapter;
    private BluetoothGattServer server;
    private BluetoothServerSocket listener;
    private BluetoothLeScanner scanner;
    private BluetoothLeAdvertiser advertiser;
    private ScanCallback scan;
    private AdvertiseCallback advertising;
    private final Map<String, Peer> peers = new LinkedHashMap<>();
    private final Map<Long, Channel> channels = new HashMap<>();
    private final Map<String, BluetoothSocket> opening = new HashMap<>();
    private final Map<String, Integer> mtu = new HashMap<>();
    private long lastTick;
    private int generation, psm;
    private volatile boolean closed;
    private boolean receiving, ready;
    volatile String status = "Starting nearby Bluetooth…";

    private static class Peer {
        final BluetoothDevice device;
        BluetoothGatt gatt;
        long seen;
        boolean discoverStarted;

        Peer(BluetoothDevice d) {
            device = d;
        }
    }

    private static class Channel {
        final long id;
        final BluetoothSocket socket;
        final AtomicBoolean stopped = new AtomicBoolean();

        Channel(long id, BluetoothSocket socket) {
            this.id = id;
            this.socket = socket;
        }

        void close() {
            if (stopped.compareAndSet(false, true)) closeSocket(socket);
        }
    }

    NativeBle(Context context) {
        this.context = context.getApplicationContext();
    }

    void start() {
        if (thread == null) {
            thread = new HandlerThread("Mycel nearby radio");
            thread.start();
        }
        radio = new Handler(thread.getLooper());
        radio.post(
                () -> {
                    manager = context.getSystemService(BluetoothManager.class);
                    adapter = manager == null ? null : manager.getAdapter();
                    try {
                        if (Build.VERSION.SDK_INT >= 33)
                            context.registerReceiver(
                                    state,
                                    new IntentFilter(BluetoothAdapter.ACTION_STATE_CHANGED),
                                    Context.RECEIVER_EXPORTED);
                        else
                            context.registerReceiver(
                                    state, new IntentFilter(BluetoothAdapter.ACTION_STATE_CHANGED));
                        receiving = true;
                    } catch (RuntimeException failure) {
                        status = "Bluetooth state unavailable";
                    }
                    startRadio();
                });
    }

    void shutdown() {
        closed = true;
        if (radio != null)
            radio.post(
                    () -> {
                        teardown("off", "Nearby Bluetooth paused");
                        if (receiving) {
                            context.unregisterReceiver(state);
                            receiving = false;
                        }
                        thread.quitSafely();
                    });
    }

    private final BroadcastReceiver state =
            new BroadcastReceiver() {
                @Override
                public void onReceive(Context c, Intent i) {
                    if (!BluetoothAdapter.ACTION_STATE_CHANGED.equals(i.getAction())) return;
                    radio.post(
                            () -> {
                                if (closed) return;
                                int s = i.getIntExtra(BluetoothAdapter.EXTRA_STATE, -1);
                                if (s == BluetoothAdapter.STATE_ON) startRadio();
                                else if (s == BluetoothAdapter.STATE_OFF
                                        || s == BluetoothAdapter.STATE_TURNING_OFF)
                                    teardown("off", "Bluetooth is off");
                            });
                }
            };

    private void startRadio() {
        if (closed || server != null) return;
        if (Core.bleInfo(1) == null) {
            status = "Waiting for Mycel";
            radio.postDelayed(this::startRadio, 1200);
            return;
        }
        try {
            // L2CAP channels need Android 10; below that nearby Bluetooth is unavailable.
            if (adapter == null || Build.VERSION.SDK_INT < 29) {
                teardown("unavailable", "Bluetooth LE unavailable");
                return;
            }
            if (!adapter.isEnabled()) {
                teardown("off", "Bluetooth is off");
                return;
            }
            scanner = adapter.getBluetoothLeScanner();
            advertiser = adapter.getBluetoothLeAdvertiser();
            if (scanner == null || advertiser == null) {
                teardown("unavailable", "Bluetooth LE scanning and advertising are unavailable");
                return;
            }
            final int token = ++generation;
            listener = adapter.listenUsingInsecureL2capChannel();
            psm = listener.getPsm();
            server = manager.openGattServer(context, serverCallback(token));
            if (server == null) throw new IOException("GATT server unavailable");
            BluetoothGattService service =
                    new BluetoothGattService(SERVICE, BluetoothGattService.SERVICE_TYPE_PRIMARY);
            service.addCharacteristic(
                    new BluetoothGattCharacteristic(
                            INFO,
                            BluetoothGattCharacteristic.PROPERTY_READ,
                            BluetoothGattCharacteristic.PERMISSION_READ));
            if (!server.addService(service)) throw new IOException("GATT service unavailable");
            BluetoothServerSocket acceptor = listener;
            io(
                    "accept",
                    () -> {
                        while (!closed) {
                            try {
                                BluetoothSocket sock = acceptor.accept();
                                if (!accepting.tryAcquire()) {
                                    closeSocket(sock);
                                    continue;
                                }
                                radio.post(
                                        () -> {
                                            try {
                                                if (!live(token)) closeSocket(sock);
                                                else opened(sock, null);
                                            } finally {
                                                accepting.release();
                                            }
                                        });
                            } catch (IOException | SecurityException end) {
                                radio.post(
                                        () -> {
                                            if (live(token)) failed("Bluetooth listener stopped");
                                        });
                                return;
                            }
                        }
                    });
            radio.postDelayed(
                    () -> {
                        if (live(token) && !ready) failed("Bluetooth service did not start");
                    },
                    12000);
        } catch (SecurityException e) {
            teardown("denied", "Nearby Bluetooth permission unavailable");
        } catch (IOException | RuntimeException e) {
            failed("Bluetooth channel unavailable");
        }
    }

    private boolean live(int token) {
        return !closed && token == generation && server != null;
    }

    private void failed(String reason) {
        teardown("unavailable", reason);
        int token = generation;
        radio.postDelayed(
                () -> {
                    if (!closed && generation == token) startRadio();
                },
                12000);
    }

    private BluetoothGattServerCallback serverCallback(int token) {
        return new BluetoothGattServerCallback() {
            @Override
            public void onServiceAdded(int result, BluetoothGattService service) {
                radio.post(
                        () -> {
                            if (!live(token)) return;
                            if (result != BluetoothGatt.GATT_SUCCESS) {
                                failed("Couldn’t publish nearby service");
                                return;
                            }
                            beginAdvertising(token);
                        });
            }

            @Override
            public void onMtuChanged(BluetoothDevice d, int size) {
                radio.post(
                        () -> {
                            if (live(token) && mtu.size() < 80) mtu.put(d.getAddress(), size);
                        });
            }

            @Override
            public void onConnectionStateChange(BluetoothDevice d, int result, int state) {
                if (state == BluetoothProfile.STATE_DISCONNECTED)
                    radio.post(
                            () -> {
                                if (live(token)) mtu.remove(d.getAddress());
                            });
            }

            @Override
            public void onCharacteristicReadRequest(
                    BluetoothDevice d,
                    int request,
                    int offset,
                    BluetoothGattCharacteristic characteristic) {
                radio.post(
                        () -> {
                            if (!live(token)) return;
                            byte[] data =
                                    INFO.equals(characteristic.getUuid())
                                            ? Core.bleInfo(psm)
                                            : null;
                            int result =
                                    data == null
                                            ? BluetoothGatt.GATT_REQUEST_NOT_SUPPORTED
                                            : offset < 0 || offset > data.length
                                                    ? BluetoothGatt.GATT_INVALID_OFFSET
                                                    : BluetoothGatt.GATT_SUCCESS;
                            byte[] response =
                                    result == BluetoothGatt.GATT_SUCCESS
                                            ? Arrays.copyOfRange(
                                                    data,
                                                    offset,
                                                    Math.min(
                                                            data.length,
                                                            offset
                                                                    + Math.max(
                                                                            22,
                                                                            mtu.getOrDefault(
                                                                                            d
                                                                                                    .getAddress(),
                                                                                            23)
                                                                                    - 1)))
                                            : new byte[0];
                            try {
                                server.sendResponse(d, request, result, offset, response);
                            } catch (SecurityException ignored) {
                                teardown("denied", "Nearby Bluetooth permission unavailable");
                            }
                        });
            }
        };
    }

    private void beginAdvertising(int token) {
        advertising =
                new AdvertiseCallback() {
                    @Override
                    public void onStartSuccess(AdvertiseSettings result) {
                        radio.post(
                                () -> {
                                    if (!live(token)) return;
                                    ready = true;
                                    status = "Available to nearby devices";
                                    event("on", null, 0, null);
                                    startScan(token);
                                    pump(token);
                                });
                    }

                    @Override
                    public void onStartFailure(int code) {
                        radio.post(
                                () -> {
                                    if (live(token)) failed("Couldn’t advertise nearby Bluetooth");
                                });
                    }
                };
        try {
            advertiser.startAdvertising(
                    new AdvertiseSettings.Builder()
                            .setAdvertiseMode(AdvertiseSettings.ADVERTISE_MODE_BALANCED)
                            .setConnectable(true)
                            .setTimeout(0)
                            .build(),
                    new AdvertiseData.Builder()
                            .addServiceUuid(new ParcelUuid(SERVICE))
                            .setIncludeDeviceName(false)
                            .build(),
                    advertising);
        } catch (RuntimeException e) {
            failed("Couldn’t advertise nearby Bluetooth");
        }
    }

    private void startScan(int token) {
        if (scan != null)
            try {
                scanner.stopScan(scan);
            } catch (RuntimeException ignored) {
            }
        scan =
                new ScanCallback() {
                    @Override
                    public void onScanResult(int type, ScanResult result) {
                        radio.post(
                                () -> {
                                    if (live(token)) discovered(result.getDevice());
                                });
                    }

                    @Override
                    public void onBatchScanResults(List<ScanResult> results) {
                        radio.post(
                                () -> {
                                    if (live(token))
                                        for (ScanResult r : results) discovered(r.getDevice());
                                });
                    }

                    @Override
                    public void onScanFailed(int code) {
                        radio.post(
                                () -> {
                                    if (live(token)) failed("Couldn’t scan nearby Bluetooth");
                                });
                    }
                };
        try {
            scanner.startScan(
                    Collections.singletonList(
                            new ScanFilter.Builder()
                                    .setServiceUuid(new ParcelUuid(SERVICE))
                                    .build()),
                    new ScanSettings.Builder().setScanMode(ScanSettings.SCAN_MODE_BALANCED).build(),
                    scan);
        } catch (RuntimeException e) {
            failed("Couldn’t scan nearby Bluetooth");
        }
    }

    private void discovered(BluetoothDevice d) {
        String id = d.getAddress();
        Peer p = peers.get(id);
        if (p == null) {
            if (peers.size() >= MAX_PEERS) {
                Iterator<Map.Entry<String, Peer>> it = peers.entrySet().iterator();
                while (it.hasNext()) {
                    Map.Entry<String, Peer> old = it.next();
                    if (old.getValue().gatt == null
                            && SystemClock.elapsedRealtime() - old.getValue().seen > 60000) {
                        it.remove();
                        break;
                    }
                }
                if (peers.size() >= MAX_PEERS) return;
            }
            p = new Peer(d);
            peers.put(id, p);
        }
        long now = SystemClock.elapsedRealtime();
        if (now - p.seen < 750) return;
        p.seen = now;
        event("discovered", id, 0, null);
    }

    private void pump(int token) {
        if (!live(token)) return;
        long now = SystemClock.elapsedRealtime();
        if (now - lastTick >= 1000) {
            if (Core.bleInfo(psm) == null) {
                failed("Waiting for Mycel");
                return;
            }
            lastTick = now;
            event("tick", null, 0, null);
        }
        for (int i = 0; i < 40; i++) {
            String raw = Core.blePoll();
            if (raw == null) break;
            try {
                JSONObject c = new JSONObject(raw);
                String op = c.getString("op"), id = c.optString("pid");
                switch (op) {
                    case "connect":
                        connect(id, token);
                        break;
                    case "readInfo":
                        read(id);
                        break;
                    case "disconnect":
                        disconnect(id);
                        break;
                    case "forget":
                        disconnect(id);
                        peers.remove(id);
                        break;
                    case "open":
                        dial(id, c.getInt("psm"), token);
                        break;
                    case "close":
                        closeChannel(c.getLong("chan"), false);
                        break;
                    case "rescan":
                        startScan(token);
                        break;
                    case "reset":
                        failed("Restarting nearby Bluetooth");
                        return;
                    default:
                        break;
                }
            } catch (SecurityException e) {
                teardown("denied", "Nearby Bluetooth permission unavailable");
                return;
            } catch (Exception e) {
                failed("Restarting nearby Bluetooth");
                return;
            }
        }
        radio.postDelayed(() -> pump(token), 60);
    }

    private void connect(String id, int token) {
        Peer peer = peers.get(id);
        if (peer == null) {
            event("connectFailed", id, 0, null);
            return;
        }
        if (peer.gatt != null) return;
        try {
            peer.discoverStarted = false;
            peer.gatt =
                    peer.device.connectGatt(
                            context,
                            false,
                            new BluetoothGattCallback() {
                                private boolean current(BluetoothGatt g) {
                                    return live(token) && peers.get(id) == peer && peer.gatt == g;
                                }

                                @Override
                                public void onConnectionStateChange(
                                        BluetoothGatt g, int code, int state) {
                                    radio.post(
                                            () -> {
                                                if (!current(g)) return;
                                                if (state == BluetoothProfile.STATE_CONNECTED
                                                        && code == BluetoothGatt.GATT_SUCCESS)
                                                    event("connected", id, 0, null);
                                                else if (state
                                                                == BluetoothProfile
                                                                        .STATE_DISCONNECTED
                                                        || code != BluetoothGatt.GATT_SUCCESS) {
                                                    peer.gatt = null;
                                                    g.close();
                                                    event("disconnected", id, 0, null);
                                                }
                                            });
                                }

                                @Override
                                public void onMtuChanged(BluetoothGatt g, int mtu, int status) {
                                    radio.post(
                                            () -> {
                                                if (current(g)) discoverService(id, peer);
                                            });
                                }

                                @Override
                                public void onServicesDiscovered(BluetoothGatt g, int status) {
                                    radio.post(
                                            () -> {
                                                if (!current(g)) return;
                                                BluetoothGattService service =
                                                        g.getService(SERVICE);
                                                BluetoothGattCharacteristic c =
                                                        service == null
                                                                ? null
                                                                : service.getCharacteristic(INFO);
                                                if (status != BluetoothGatt.GATT_SUCCESS
                                                        || c == null
                                                        || !g.readCharacteristic(c))
                                                    event("infoFailed", id, 0, null);
                                            });
                                }

                                @Override
                                public void onCharacteristicRead(
                                        BluetoothGatt g,
                                        BluetoothGattCharacteristic c,
                                        int status) {
                                    report(g, c.getUuid(), c.getValue(), status);
                                }

                                @Override
                                public void onCharacteristicRead(
                                        BluetoothGatt g,
                                        BluetoothGattCharacteristic c,
                                        byte[] value,
                                        int status) {
                                    report(g, c.getUuid(), value, status);
                                }

                                private void report(
                                        BluetoothGatt g, UUID uuid, byte[] value, int status) {
                                    byte[] copy = value == null ? null : value.clone();
                                    radio.post(
                                            () -> {
                                                if (current(g) && INFO.equals(uuid))
                                                    event(
                                                            status == BluetoothGatt.GATT_SUCCESS
                                                                            && copy != null
                                                                    ? "info"
                                                                    : "infoFailed",
                                                            id,
                                                            0,
                                                            copy);
                                            });
                                }
                            },
                            BluetoothDevice.TRANSPORT_LE);
        } catch (RuntimeException e) {
            peer.gatt = null;
        }
        if (peer.gatt == null) event("connectFailed", id, 0, null);
    }

    private void read(String id) {
        Peer p = peers.get(id);
        if (p == null || p.gatt == null) {
            event("infoFailed", id, 0, null);
            return;
        }
        BluetoothGatt expected = p.gatt;
        p.discoverStarted = false;
        try {
            if (expected.requestMtu(247)) {
                radio.postDelayed(
                        () -> {
                            if (peers.get(id) == p && p.gatt == expected) discoverService(id, p);
                        },
                        1200);
                return;
            }
        } catch (RuntimeException ignored) {
        }
        discoverService(id, p);
    }

    private void discoverService(String id, Peer p) {
        if (p.discoverStarted || p.gatt == null) return;
        p.discoverStarted = true;
        try {
            if (p.gatt.discoverServices()) return;
        } catch (RuntimeException ignored) {
        }
        event("infoFailed", id, 0, null);
    }

    private void disconnect(String id) {
        BluetoothSocket pending = opening.remove(id);
        closeSocket(pending);
        Peer p = peers.get(id);
        if (p == null || p.gatt == null) return;
        BluetoothGatt g = p.gatt;
        p.gatt = null;
        try {
            g.disconnect();
        } catch (RuntimeException ignored) {
        }
        try {
            g.close();
        } catch (RuntimeException ignored) {
        }
    }

    private void dial(String id, int port, int token) {
        Peer p = peers.get(id);
        if (p == null
                || Build.VERSION.SDK_INT < 29
                || opening.size() >= MAX_OPENING
                || channels.size() + opening.size() >= MAX_CHANNELS
                || port <= 0
                || port > 65535) {
            event("openFailed", id, 0, null);
            return;
        }
        if (opening.containsKey(id)) return;
        try {
            BluetoothSocket socket = p.device.createInsecureL2capChannel(port);
            opening.put(id, socket);
            radio.postDelayed(
                    () -> {
                        if (opening.remove(id, socket)) {
                            closeSocket(socket);
                            if (live(token)) event("openFailed", id, 0, null);
                        }
                    },
                    12000);
            io(
                    "connect",
                    () -> {
                        try {
                            socket.connect();
                            radio.post(
                                    () -> {
                                        if (!live(token) || !opening.remove(id, socket))
                                            closeSocket(socket);
                                        else opened(socket, id);
                                    });
                        } catch (IOException | RuntimeException e) {
                            closeSocket(socket);
                            radio.post(
                                    () -> {
                                        if (opening.remove(id, socket) && live(token))
                                            event("openFailed", id, 0, null);
                                    });
                        }
                    });
        } catch (IOException | RuntimeException e) {
            event("openFailed", id, 0, null);
        }
    }

    private void opened(BluetoothSocket socket, String id) {
        if (channels.size() >= MAX_CHANNELS) {
            closeSocket(socket);
            if (id != null) event("openFailed", id, 0, null);
            return;
        }
        Channel c = new Channel(channelIds.getAndIncrement(), socket);
        if (!event("opened", id, c.id, null)) {
            c.close();
            return;
        }
        channels.put(c.id, c);
        io(
                "receive",
                () -> {
                    try {
                        InputStream stream = socket.getInputStream();
                        byte[] buf = new byte[8192];
                        while (!closed && !c.stopped.get()) {
                            int n = stream.read(buf);
                            if (n < 0 || n > 0 && !Core.bleRx(c.id, Arrays.copyOf(buf, n))) break;
                        }
                    } catch (IOException | RuntimeException ignored) {
                    } finally {
                        radio.post(() -> closeChannel(c.id, true));
                    }
                });
        io(
                "send",
                () -> {
                    try {
                        OutputStream stream = socket.getOutputStream();
                        while (!closed && !c.stopped.get()) {
                            byte[] data = Core.bleTx(c.id);
                            if (data == null) {
                                SystemClock.sleep(16);
                                continue;
                            }
                            stream.write(data);
                        }
                    } catch (IOException | RuntimeException ignored) {
                    } finally {
                        radio.post(() -> closeChannel(c.id, true));
                    }
                });
    }

    private void closeChannel(long id, boolean notify) {
        Channel c = channels.remove(id);
        if (c == null) return;
        c.close();
        if (notify) event("closed", null, id, null);
    }

    private static boolean event(String type, String peer, long channel, byte[] value) {
        return Core.bleEvent(type, peer, channel, value);
    }

    private void teardown(String type, String detail) {
        ++generation;
        ready = false;
        status = detail;
        if (scan != null && scanner != null)
            try {
                scanner.stopScan(scan);
            } catch (RuntimeException ignored) {
            }
        scan = null;
        if (advertising != null && advertiser != null)
            try {
                advertiser.stopAdvertising(advertising);
            } catch (RuntimeException ignored) {
            }
        advertising = null;
        if (listener != null)
            try {
                listener.close();
            } catch (IOException ignored) {
            }
        listener = null;
        for (long c : new ArrayList<>(channels.keySet())) closeChannel(c, false);
        for (String p : new ArrayList<>(peers.keySet())) disconnect(p);
        peers.clear();
        opening.clear();
        mtu.clear();
        if (server != null)
            try {
                server.close();
            } catch (RuntimeException ignored) {
            }
        server = null;
        psm = 0;
        event(type, null, 0, null);
    }

    private static void closeSocket(BluetoothSocket socket) {
        if (socket != null)
            try {
                socket.close();
            } catch (IOException ignored) {
            }
    }

    private static void io(String name, Runnable work) {
        Thread t = new Thread(work, "Mycel BLE " + name);
        t.setDaemon(true);
        t.start();
    }
}
