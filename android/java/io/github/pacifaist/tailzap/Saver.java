// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

package io.github.pacifaist.tailzap;

import android.content.ContentResolver;
import android.content.ContentValues;
import android.net.Uri;
import android.os.Environment;
import android.provider.MediaStore;
import android.util.Base64;
import android.webkit.MimeTypeMap;

import java.io.IOException;
import java.io.OutputStream;
import java.util.Locale;

/**
 * Puts files that have arrived into the folder "Download/tailzap", and pictures of a call into
 * "Pictures/tailzap". Needs no permission for that.
 */
final class Saver {
    private final ContentResolver files;
    private int number;
    private Uri place;
    private OutputStream way;

    Saver(ContentResolver files) {
        this.files = files;
    }

    /** Starts a file. Returns its number, or -1 if there is no place for it. */
    synchronized int begin(String name, boolean picture) {
        giveUp();
        ContentValues about = new ContentValues();
        about.put(MediaStore.MediaColumns.DISPLAY_NAME, name);
        about.put(MediaStore.MediaColumns.MIME_TYPE, kind(name));
        String folder = picture ? Environment.DIRECTORY_PICTURES : Environment.DIRECTORY_DOWNLOADS;
        about.put(MediaStore.MediaColumns.RELATIVE_PATH, folder + "/tailzap");
        // Nobody else sees it before it is complete.
        about.put(MediaStore.MediaColumns.IS_PENDING, 1);
        try {
            place = files.insert(picture ? MediaStore.Images.Media.EXTERNAL_CONTENT_URI
                    : MediaStore.Downloads.EXTERNAL_CONTENT_URI, about);
            way = place == null ? null : files.openOutputStream(place);
        } catch (IOException | RuntimeException refused) {
            way = null;
        }
        if (way == null) {
            giveUp();
            return -1;
        }
        return ++number;
    }

    synchronized boolean write(int file, String base64) {
        if (file != number || way == null) return false;
        try {
            way.write(Base64.decode(base64, Base64.DEFAULT));
            return true;
        } catch (IOException | IllegalArgumentException full) {
            giveUp();
            return false;
        }
    }

    synchronized boolean end(int file) {
        if (file != number || way == null) return false;
        try {
            way.close();
            way = null;
            ContentValues done = new ContentValues();
            done.put(MediaStore.MediaColumns.IS_PENDING, 0);
            files.update(place, done, null, null);
            place = null;
            return true;
        } catch (IOException | RuntimeException full) {
            giveUp();
            return false;
        }
    }

    /** Half a file is of no use. */
    private void giveUp() {
        try {
            if (way != null) way.close();
        } catch (IOException ignored) {
            // It goes away anyway.
        }
        try {
            if (place != null) files.delete(place, null, null);
        } catch (RuntimeException ignored) {
            // Android removes unfinished files after a week.
        }
        way = null;
        place = null;
    }

    /** What is inside, so that Android knows which apps can open it. */
    private static String kind(String name) {
        String ending = name.substring(name.lastIndexOf('.') + 1).toLowerCase(Locale.ROOT);
        String kind = MimeTypeMap.getSingleton().getMimeTypeFromExtension(ending);
        return kind == null ? "application/octet-stream" : kind;
    }
}
