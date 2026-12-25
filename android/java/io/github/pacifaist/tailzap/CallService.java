// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

package io.github.pacifaist.tailzap;

import android.Manifest;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ServiceInfo;
import android.graphics.drawable.Icon;
import android.os.Build;
import android.os.IBinder;

/**
 * Tells Android and the person that a call is going on. Without this, Android takes the microphone and
 * the camera away as soon as the person looks at another app.
 */
public final class CallService extends Service {
    private static final String HANG_UP = "hang-up";
    static final String TOGETHER = "together";
    private static final String CHANNEL = "calls";
    private static final int NOTE = 1;

    @Override
    public int onStartCommand(Intent intent, int flags, int id) {
        if (intent != null && HANG_UP.equals(intent.getAction())) {
            if (MainActivity.hangUp != null) MainActivity.hangUp.run();
            return START_NOT_STICKY;
        }
        boolean together = intent != null && intent.getBooleanExtra(TOGETHER, false);
        try {
            if (Build.VERSION.SDK_INT >= 30) startForeground(NOTE, note(together), devices());
            else startForeground(NOTE, note(together));
        } catch (RuntimeException refused) {
            // Then the call only goes on while it can be seen.
            stopSelf();
        }
        return START_NOT_STICKY;
    }

    private Notification note(boolean together) {
        NotificationChannel channel =
                new NotificationChannel(CHANNEL, Words.get(this, R.string.calls), NotificationManager.IMPORTANCE_LOW);
        getSystemService(NotificationManager.class).createNotificationChannel(channel);
        int fixed = PendingIntent.FLAG_IMMUTABLE;
        Intent back = new Intent(this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP);
        Intent end = new Intent(this, CallService.class).setAction(HANG_UP);
        Notification.Builder note = new Notification.Builder(this, CHANNEL)
                .setSmallIcon(R.drawable.bolt)
                .setColor(getColor(R.color.field))
                .setContentTitle(Words.get(this, together ? R.string.in_a_call : R.string.waiting))
                .setContentText(Words.get(this, R.string.go_back))
                .setCategory(Notification.CATEGORY_CALL)
                .setOngoing(true)
                .setShowWhen(false)
                .setContentIntent(PendingIntent.getActivity(this, 0, back, fixed));
        if (together) {
            note.addAction(new Notification.Action.Builder(Icon.createWithResource(this, R.drawable.bolt),
                    Words.get(this, R.string.hang_up), PendingIntent.getService(this, 0, end, fixed)).build());
        }
        return note.build();
    }

    /** Android wants to know what is used, and refuses what the person has not allowed. */
    private int devices() {
        int devices = 0;
        if (isAllowed(Manifest.permission.RECORD_AUDIO)) devices |= ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE;
        if (isAllowed(Manifest.permission.CAMERA)) devices |= ServiceInfo.FOREGROUND_SERVICE_TYPE_CAMERA;
        return devices;
    }

    private boolean isAllowed(String permission) {
        return checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED;
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
