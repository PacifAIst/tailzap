// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

package io.github.pacifaist.tailzap;

import java.net.IDN;
import java.util.Locale;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * The address of a server, and the secret of a call if there is one. This class knows nothing about
 * Android, so that it can be tested anywhere.
 */
final class Link {
    /** A link in the middle of a message, with the part after the "#". */
    private static final Pattern LINK =
            Pattern.compile("https://([^\\s/?#<>\"]+)/?#([A-Za-z0-9_-]{20,120})(?![A-Za-z0-9_-])");
    private static final Pattern HOST =
            Pattern.compile("(?=.{1,253}$)([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\\.)+[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?");
    private static final Pattern PORT = Pattern.compile("[1-9][0-9]{0,4}");

    /** Such as "tailzap.example.com". */
    final String server;
    /** What only the two people know. It never leaves the phone. */
    final String secret;

    private Link(String server, String secret) {
        this.server = server;
        this.secret = secret;
    }

    /** Finds the first link to a call in a text. Returns null if there is none. */
    static Link find(String text) {
        if (text == null) return null;
        Matcher found = LINK.matcher(text);
        while (found.find()) {
            String server = server(found.group(1));
            if (server != null) return new Link(server, found.group(2));
        }
        return null;
    }

    /**
     * Understands what someone types as the address of a server. Returns it without "https://" and
     * without a "/" at the end, or null if it is not an address.
     */
    static String server(String typed) {
        if (typed == null) return null;
        String text = typed.trim().toLowerCase(Locale.ROOT);
        if (text.startsWith("https://")) text = text.substring(8);
        int end = text.indexOf('/');
        if (end >= 0) {
            // More than the name of a server would be another page.
            if (end != text.length() - 1) return null;
            text = text.substring(0, end);
        }
        String port = "";
        int colon = text.indexOf(':');
        if (colon >= 0) {
            port = text.substring(colon + 1);
            text = text.substring(0, colon);
            if (!PORT.matcher(port).matches() || Integer.parseInt(port) > 65535) return null;
            port = port.equals("443") ? "" : ":" + port;
        }
        try {
            text = IDN.toASCII(text);
        } catch (IllegalArgumentException notAName) {
            return null;
        }
        return HOST.matcher(text).matches() ? text + port : null;
    }

    /** What the page shows: its address, and the secret after the "#". */
    static String address(String server, String secret) {
        return "https://" + server + "/" + (secret == null ? "" : "#" + secret);
    }
}
