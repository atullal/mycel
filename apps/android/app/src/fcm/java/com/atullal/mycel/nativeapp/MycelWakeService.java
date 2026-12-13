package com.atullal.mycel.nativeapp;

import com.google.firebase.messaging.FirebaseMessagingService;
import com.google.firebase.messaging.RemoteMessage;

/**
 * A provider push can request a sync. Only the authenticated native node can produce a message
 * alert.
 */
public final class MycelWakeService extends FirebaseMessagingService {
    @Override
    public void onNewToken(String token) {
        if (WakeDelivery.enabled(this)) WakeDelivery.enqueue(this);
    }

    @Override
    public void onMessageReceived(RemoteMessage message) {
        String challenge = message.getData().get("mycel_challenge");
        if (challenge != null || "1".equals(message.getData().get("mycel_wake")))
            WakeDelivery.received(this, challenge);
    }
}
