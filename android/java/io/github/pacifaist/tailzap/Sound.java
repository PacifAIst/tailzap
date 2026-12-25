// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

package io.github.pacifaist.tailzap;

import android.annotation.SuppressLint;
import android.content.Context;
import android.media.AudioAttributes;
import android.media.AudioDeviceCallback;
import android.media.AudioDeviceInfo;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.AudioPlaybackConfiguration;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;

/**
 * Where the other person's voice comes out.
 *
 * <p>Android likes to play calls through the small speaker for the ear, and nobody holds a video call to
 * the ear. So a headset is used if there is one, and otherwise the loudspeaker, until the person wants
 * something else. The part of Android that shows pages tries the same, but not on every phone.
 *
 * <p>Not every phone plays the voice as a call. Some play it like music, at the volume of music, which many
 * people keep at zero, and then Android alone decides where it is heard. So the keys at the side always
 * change the volume that is in use, and no call starts with silence.
 */
@SuppressWarnings("deprecation") // Android 10 and 11 only know the old names of some things.
final class Sound {
    /** The page has the same numbers, in phone.rs. */
    static final int LOUD = 0;
    static final int EAR = 1;
    static final int HEAD = 2;
    /** Wherever Android wants, such as in a headset if there is one. */
    static final int FREE = 3;
    private static final int NOWHERE = -1;

    /** Below this part of the full volume, the person may think that there is no sound. */
    private static final float QUIET = 0.3f;
    private static final float ENOUGH = 0.45f;
    private static final long AGAIN_MS = 1_500;

    interface Listener {
        /** The sound comes out somewhere else now, or the keys at the side change another volume. */
        void changed(int way, int stream);
    }

    private final AudioManager sound;
    private final Listener listener;
    private final Handler clock = new Handler(Looper.getMainLooper());
    private final AudioFocusRequest focus;
    private boolean on;
    /** What the person has chosen. */
    private int wish = NOWHERE;
    private int way = NOWHERE;
    /** The volume that is in use. Android chooses as long as nothing can be heard. */
    private int stream = AudioManager.USE_DEFAULT_STREAM_TYPE;
    private boolean checked;
    /** How often this has looked during this call. */
    private int looks;
    /** Whether Android had to send the sound somewhere. */
    private boolean sent;
    /** The volume that was too low, if there was one: which, what it was, and what it is now. */
    private int raised = NOWHERE;
    private int before;
    private int after;

    private final AudioDeviceCallback devices = new AudioDeviceCallback() {
        @Override
        public void onAudioDevicesAdded(AudioDeviceInfo[] added) {
            // Someone who puts on a headset wants to use it.
            for (AudioDeviceInfo device : added) if (on && way != NOWHERE && way(device) == HEAD) wish = NOWHERE;
            look();
        }

        @Override
        public void onAudioDevicesRemoved(AudioDeviceInfo[] removed) {
            look();
        }
    };
    private final Runnable again = new Runnable() {
        @Override
        public void run() {
            look();
            clock.postDelayed(this, AGAIN_MS);
        }
    };

    Sound(Context context, Listener listener) {
        this.sound = context.getSystemService(AudioManager.class);
        this.listener = listener;
        AudioAttributes voice = new AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_VOICE_COMMUNICATION)
                .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build();
        this.focus = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT)
                .setAudioAttributes(voice)
                .setOnAudioFocusChangeListener(new AudioManager.OnAudioFocusChangeListener() {
                    @Override
                    public void onAudioFocusChange(int change) {
                        // A real phone call mutes this one by itself.
                    }
                }).build();
    }

    /** A call has started. Music from other apps stops. */
    void start() {
        if (on) return;
        on = true;
        checked = false;
        looks = 0;
        sound.requestAudioFocus(focus);
        sound.registerAudioDeviceCallback(devices, clock);
        // Other parts of Android may change their mind during the call, so keep looking.
        clock.post(again);
    }

    void stop() {
        if (!on) return;
        on = false;
        clock.removeCallbacks(again);
        sound.unregisterAudioDeviceCallback(devices);
        sound.abandonAudioFocusRequest(focus);
        let();
        // As it was before, unless the person has chosen another volume.
        if (raised != NOWHERE && sound.getStreamVolume(raised) == after) volume(raised, before, 0);
        raised = NOWHERE;
        wish = NOWHERE;
        way = NOWHERE;
        stream = AudioManager.USE_DEFAULT_STREAM_TYPE;
    }

    /** The person wants the sound somewhere else: goes on to the next place that this phone has. */
    void next() {
        if (!on || way == FREE) return;
        int next = way;
        do next = (next + 1) % 3; while (!has(next) && next != way);
        wish = next;
        look();
    }

    /** Sends the sound where it should be, if it isn't there. */
    private void look() {
        if (!on) return;
        looks++;
        int used = stream();
        int now = has(wish) ? wish : has(HEAD) ? HEAD : LOUD;
        if (used == AudioManager.STREAM_MUSIC) let();
        else send(now);
        if (used != AudioManager.STREAM_VOICE_CALL) now = FREE;
        if (now != way || used != stream) {
            way = now;
            stream = used;
            listener.changed(way, stream);
        } else if (!checked && stream != AudioManager.USE_DEFAULT_STREAM_TYPE) {
            // It was the same twice, so this is the voice, and not only the sound of a splash.
            checked = true;
            int most = sound.getStreamMaxVolume(stream);
            before = sound.getStreamVolume(stream);
            if (before < QUIET * most) {
                volume(stream, Math.round(ENOUGH * most), AudioManager.FLAG_SHOW_UI);
                raised = stream;
                after = sound.getStreamVolume(stream);
            }
        }
    }

    private void volume(int which, int volume, int flags) {
        try {
            sound.setStreamVolume(which, volume, flags);
        } catch (SecurityException refused) {
            // The person doesn't want to be disturbed by anything right now.
        }
    }

    private void send(int now) {
        if (Build.VERSION.SDK_INT >= 31) {
            AudioDeviceInfo wanted = device(now);
            AudioDeviceInfo used = sound.getCommunicationDevice();
            if (wanted != null && (used == null || used.getId() != wanted.getId())) sound.setCommunicationDevice(wanted);
        } else if (sound.isSpeakerphoneOn() != (now == LOUD)) {
            sound.setSpeakerphoneOn(now == LOUD);
        }
        sent = true;
    }

    /** Leaves the choice to Android again. */
    private void let() {
        if (!sent) return;
        sent = false;
        if (Build.VERSION.SDK_INT >= 31) sound.clearCommunicationDevice();
        else sound.setSpeakerphoneOn(false);
    }

    private boolean has(int way) {
        if (way == NOWHERE) return false;
        return way == LOUD || device(way) != null;
    }

    private AudioDeviceInfo device(int way) {
        if (Build.VERSION.SDK_INT >= 31) {
            for (AudioDeviceInfo device : sound.getAvailableCommunicationDevices()) if (way(device) == way) return device;
        } else {
            for (AudioDeviceInfo device : sound.getDevices(AudioManager.GET_DEVICES_OUTPUTS)) if (way(device) == way) return device;
        }
        return null;
    }

    @SuppressLint("InlinedApi")
    private static int way(AudioDeviceInfo device) {
        switch (device.getType()) {
            case AudioDeviceInfo.TYPE_BUILTIN_SPEAKER: return LOUD;
            case AudioDeviceInfo.TYPE_BUILTIN_EARPIECE: return EAR;
            case AudioDeviceInfo.TYPE_WIRED_HEADSET:
            case AudioDeviceInfo.TYPE_WIRED_HEADPHONES:
            case AudioDeviceInfo.TYPE_USB_HEADSET:
            case AudioDeviceInfo.TYPE_BLUETOOTH_SCO:
            case AudioDeviceInfo.TYPE_BLE_HEADSET:
            case AudioDeviceInfo.TYPE_HEARING_AID: return HEAD;
            default: return NOWHERE;
        }
    }

    /** Which volume belongs to the other person's voice: the one of calls, or the one of music. */
    private int stream() {
        boolean music = false;
        for (AudioPlaybackConfiguration player : sound.getActivePlaybackConfigurations()) {
            int usage = player.getAudioAttributes().getUsage();
            if (usage == AudioAttributes.USAGE_VOICE_COMMUNICATION) return AudioManager.STREAM_VOICE_CALL;
            music |= usage == AudioAttributes.USAGE_MEDIA;
        }
        if (music) return AudioManager.STREAM_MUSIC;
        // Android doesn't mention a sound whose volume is at zero, and that is the one to find. But the part of
        // Android that shows pages asks for this mode before it plays anything as a call.
        if (looks < 2) return AudioManager.USE_DEFAULT_STREAM_TYPE;
        boolean call = sound.getMode() == AudioManager.MODE_IN_COMMUNICATION;
        return call ? AudioManager.STREAM_VOICE_CALL : AudioManager.STREAM_MUSIC;
    }
}
