// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

package io.github.pacifaist.tailzap;

import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.regex.Pattern;

/**
 * The page. All of it is inside the app, so no server can hand out a changed one. This class knows
 * nothing about Android, so that it can be tested anywhere.
 */
final class Site {
    /** Opens a file of the page. */
    interface Files {
        InputStream open(String name) throws IOException;
    }

    /** Names of files have only these letters, and no folder starts with a dot. */
    private static final Pattern NAME = Pattern.compile("([A-Za-z0-9_-][A-Za-z0-9_.-]*/)*[A-Za-z0-9-][A-Za-z0-9_.-]*");

    private static final Pattern FILM = Pattern.compile("/film/[A-Za-z0-9_-]{11}");

    /** What a web server says about its connection and about other sites means nothing inside an app. */
    private static final List<String> RULES = Arrays.asList(
            "Content-Security-Policy", "Permissions-Policy", "Referrer-Policy", "X-Content-Type-Options");

    private final Files files;
    /** The same rules that the web server gives to a browser. */
    final Map<String, String> headers;

    Site(Files files) throws IOException {
        this.files = files;
        this.headers = Collections.unmodifiableMap(headers(files.open("_headers")));
    }

    /** Whether this is the page itself. Nothing else may ever fill the window. */
    static boolean isPage(String path) {
        return path == null || path.isEmpty() || path.equals("/");
    }

    /** Which file belongs to an address, or null if there can't be one. */
    static String name(String path) {
        if (isPage(path)) return "index.html";
        String name = path.substring(1);
        return path.charAt(0) == '/' && NAME.matcher(name).matches() && !name.contains("..") ? name : null;
    }

    /** Whether this is where the server has the picture of a film. See tube.rs. */
    static boolean isFilm(String path) {
        return path != null && FILM.matcher(path).matches();
    }

    /** What is inside a file. Browsers refuse programs that don't say what they are. */
    static String kind(String name) {
        switch (name.substring(name.lastIndexOf('.') + 1).toLowerCase(Locale.ROOT)) {
            case "html": return "text/html";
            case "js": return "text/javascript";
            case "css": return "text/css";
            case "wasm": return "application/wasm";
            case "svg": return "image/svg+xml";
            case "png": return "image/png";
            case "woff2": return "font/woff2";
            case "webmanifest": return "application/manifest+json";
            case "txt": case "md": return "text/plain";
            case "tflite": return "application/octet-stream";
            default: return "text/plain";
        }
    }

    static boolean isText(String kind) {
        return kind.startsWith("text/") || kind.endsWith("json") || kind.endsWith("xml");
    }

    /** Opens the file at an address. Returns null if there is none. */
    InputStream open(String name) {
        try {
            return name == null ? null : files.open(name);
        } catch (IOException missing) {
            return null;
        }
    }

    /** Reads the file "_headers": a line for the pages, and below it one rule in each line. */
    private static Map<String, String> headers(InputStream file) throws IOException {
        Map<String, String> headers = new LinkedHashMap<>();
        boolean all = false;
        try (BufferedReader lines = new BufferedReader(new InputStreamReader(file, StandardCharsets.UTF_8))) {
            for (String line = lines.readLine(); line != null; line = lines.readLine()) {
                int colon = line.indexOf(':');
                if (!line.startsWith(" ")) {
                    all = line.trim().equals("/*");
                } else if (all && colon > 0 && RULES.contains(line.substring(0, colon).trim())) {
                    headers.put(line.substring(0, colon).trim(), line.substring(colon + 1).trim());
                }
            }
        }
        if (headers.size() != RULES.size()) throw new IOException("rules are missing");
        return headers;
    }
}
