// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

package io.github.pacifaist.tailzap;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;

import java.io.File;
import java.io.FileNotFoundException;
import java.io.FileOutputStream;
import java.io.IOException;
import java.util.Arrays;

/**
 * Holds one picture, the last QR code that the person has shared or copied. Android lets only the app
 * read it that the person has chosen for that. The picture is gone when the app starts the next time.
 */
public final class Shelf extends ContentProvider {
    private static final String[] ABOUT = {OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE};

    private static File folder(Context context) {
        return new File(context.getCacheDir(), "shelf");
    }

    /** Puts a picture there, in place of the one before. Returns its address. */
    static Uri put(Context context, byte[] picture) throws IOException {
        File folder = folder(context);
        if (!folder.isDirectory() && !folder.mkdirs()) throw new IOException("no folder");
        // Another picture has another name, because some apps remember what they have seen. The same one
        // keeps its name, so that it can be shared after it was copied, and still be pasted.
        String name = "tailzap-" + Integer.toHexString(Arrays.hashCode(picture)) + ".png";
        File place = new File(folder, name);
        if (place.length() != picture.length) {
            clear(context);
            try (FileOutputStream file = new FileOutputStream(place)) {
                file.write(picture);
            }
        }
        return new Uri.Builder().scheme("content").authority(context.getPackageName() + ".shelf").appendPath(name).build();
    }

    static void clear(Context context) {
        File[] old = folder(context).listFiles();
        for (int at = 0; old != null && at < old.length; at++) {
            if (!old[at].delete()) old[at].deleteOnExit();
        }
    }

    /** The picture with this address. */
    private File find(Uri address) {
        File[] all = folder(getContext()).listFiles();
        for (int at = 0; all != null && at < all.length; at++) {
            if (all[at].getName().equals(address.getLastPathSegment())) return all[at];
        }
        return null;
    }

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public String getType(Uri address) {
        return "image/png";
    }

    @Override
    public ParcelFileDescriptor openFile(Uri address, String mode) throws FileNotFoundException {
        File file = find(address);
        if (file == null || !mode.equals("r")) throw new FileNotFoundException("no such picture");
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY);
    }

    /** The name and the size, which is all that other apps ask for. */
    @Override
    public Cursor query(Uri address, String[] wanted, String which, String[] values, String order) {
        String[] columns = wanted == null ? ABOUT : wanted;
        MatrixCursor answer = new MatrixCursor(columns, 1);
        File file = find(address);
        if (file == null) return answer;
        MatrixCursor.RowBuilder row = answer.newRow();
        for (String column : columns) {
            if (OpenableColumns.DISPLAY_NAME.equals(column)) row.add("tailzap.png");
            else if (OpenableColumns.SIZE.equals(column)) row.add(file.length());
            else row.add(null);
        }
        return answer;
    }

    @Override
    public Uri insert(Uri address, ContentValues values) {
        throw new UnsupportedOperationException();
    }

    @Override
    public int delete(Uri address, String which, String[] values) {
        throw new UnsupportedOperationException();
    }

    @Override
    public int update(Uri address, ContentValues values, String which, String[] arguments) {
        throw new UnsupportedOperationException();
    }
}
