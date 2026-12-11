# Private Mycel keeper

A dedicated keeper holds the signed, encrypted history of rooms that give it Mycel’s relay role. A friend can retrieve that history after the sender disconnects. Both the sender and recipient eventually need a working path to the keeper. Its signed card authenticates its device identity. Reachability and uptime depend on the host and the network.

## Run on Linux

Build the CLI from the checked-out version using `cargo build --locked --release -p mycel-cli`. Install `target/release/mycel` at `/usr/local/bin/mycel` and the supplied unit at `/etc/systemd/system/mycel-keeper.service`. Create `/etc/mycel/keeper.env` with the following settings. Replace the placeholder with the full 64-character hexadecimal device ID of a chat administrator. Separate multiple approved devices with commas.

```ini
MYCEL_KEEPER_ADMINS=FULL_ADMIN_DEVICE_ID
MYCEL_KEEPER_MAX_SPACES=256
MYCEL_KEEPER_HISTORY_MB=512
```

Run `systemctl daemon-reload` and `systemctl enable --now mycel-keeper`. Retrieve the full signed keeper code with `journalctl -u mycel-keeper` and give it to the authorized admin. The native app’s default keeper setting grants a relay-only membership in chats that device administers. A manually selected keeper can be added to just one chat. The admin list authenticates the signer of the relay grant, so another current member can carry a valid invitation.

## Storage and retention

The service counts distinct spaces, signed membership records, encrypted message envelopes and their keys in storage. Defaults are 256 rooms and 512 MiB of history. Reopening the service reconstructs usage from the database before it accepts traffic. At capacity it continues serving held records and refuses additional records. Raising a limit and restarting permits devices to retry. Lowering a limit preserves existing records. Omitting `MYCEL_KEEPER_ADMINS` enables invitations from any space administrator who has the keeper’s ID. Keep the allowlist set for a private service.

A keeper retains held history between restarts. Removing its membership ends future replication. Previously held ciphertext can remain on its disk. redb metadata, temporary writes and media files consume additional space. Place the state directory on a volume or apply a filesystem quota sized for those files if the operator needs a hard physical disk limit. Store-and-forward custody on an ordinary device has separate consent, capacity and expiry controls.

Run `journalctl -u mycel-keeper --since today` to check starts and accepted spaces. To verify the path, have the recipient close Mycel, send a distinctive message, wait for the sender to show Sent, shut down the sender, restart the keeper and open the recipient on another network. The recipient must see the message once. An empty keeper or a new service identity cannot serve a prior keeper’s history.
