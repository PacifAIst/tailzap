// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

package io.github.pacifaist.tailzap;

import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.stream.Collectors;
import java.util.stream.Stream;

/** Tests the parts of the app that know nothing about Android. build.sh runs it before every build. */
public final class Checks {
    private static int count;

    private static void same(Object real, Object expected) {
        count++;
        if (!Objects.equals(real, expected)) throw new AssertionError("got " + real + ", expected " + expected);
    }

    private static void link(String text, String server, String secret) {
        Link link = Link.find(text);
        same(link == null ? null : link.server, server);
        same(link == null ? null : link.secret, secret);
    }

    public static void main(String[] arguments) throws IOException {
        servers();
        links();
        names();
        films();
        page(Paths.get(arguments[0]));
        words(Paths.get("res"));
        System.out.println(count + " checks passed");
    }

    private static void servers() {
        same(Link.server("tailzap.example.com"), "tailzap.example.com");
        same(Link.server("  HTTPS://Tailzap.Example.com/ "), "tailzap.example.com");
        same(Link.server("tailzap.my-name.workers.dev"), "tailzap.my-name.workers.dev");
        same(Link.server("example.com:8443"), "example.com:8443");
        same(Link.server("example.com:443"), "example.com");
        same(Link.server("jaén.example"), "xn--jan-cma.example");
        for (String wrong : new String[] {null, "", "tailzap", "http://example.com", "example.com/other", "example.com:0",
            "example.com:99999", "example.com:", "me@example.com", "a b.example", ".example.com", "example.com.",
            "example..com", "-a.example", "javascript:alert(1)", "https://", "example.com?x", "example.com#x"}) {
            same(Link.server(wrong), null);
        }
    }

    private static void films() {
        same(Site.isPage("/"), true);
        same(Site.isPage(""), true);
        same(Site.isPage("/film/dQw4w9WgXcQ"), false);
        same(Site.isPage("/index.html"), false);
        same(Site.isFilm("/film/dQw4w9WgXcQ"), true);
        for (String wrong : new String[] {null, "", "/", "/film/", "/film/dQw4w9WgXcQ/", "/film/../index.html", "/film/dQw4w9WgXc%",
            "/films/dQw4w9WgXcQ", "/x/film/dQw4w9WgXcQ"}) {
            same(Site.isFilm(wrong), false);
        }
    }

    private static void links() {
        String secret = "AfRVV3lxRVV3lxRVV3lxRVV3lxRVV3lxRVV3lxRVV3lx_-";
        String link = "https://tailzap.example.com/#" + secret;
        link(link, "tailzap.example.com", secret);
        link("Call me: " + link + " now!", "tailzap.example.com", secret);
        link("Call me (" + link + ").", "tailzap.example.com", secret);
        link("See https://example.org/page#top and\n" + link, "tailzap.example.com", secret);
        link("https://tailzap.example.com#" + secret, "tailzap.example.com", secret);
        link("https://example.com:8443/#" + secret, "example.com:8443", secret);
        for (String wrong : new String[] {null, "", "hello", "https://tailzap.example.com/", "https://example.com/#short",
            "http://tailzap.example.com/#" + secret, "https://a@b.example/#" + secret, "https://example.com/x/#" + secret,
            "https://nothing/#" + secret, "https://example.com/#" + new String(new char[200]).replace('\0', 'a')}) {
            link(wrong, null, null);
        }
        same(Link.address("example.com", null), "https://example.com/");
        same(Link.address("example.com", "abc"), "https://example.com/#abc");
    }

    private static void names() {
        same(Site.name("/"), "index.html");
        same(Site.name(""), "index.html");
        same(Site.name(null), "index.html");
        same(Site.name("/tz_web.js"), "tz_web.js");
        same(Site.name("/fonts/a-b_c.woff2"), "fonts/a-b_c.woff2");
        for (String wrong : new String[] {"/../secret", "/a/../b", "//a", "/a//b", "/_headers", "/.git", "/a/.b", "/a/", "x", "/a b", "/a%20b"}) {
            same(Site.name(wrong), null);
        }
    }

    /** What the app itself says is there in every language. The names stay the same. */
    private static void words(Path folder) throws IOException {
        List<String> english = names(folder.resolve("values/strings.xml"));
        same(english.remove("name") && english.remove("server"), true);
        same(english.size() > 8, true);
        for (String language : new String[] {"es", "ja", "zh"}) {
            same(names(folder.resolve("values-" + language + "/strings.xml")), english);
        }
    }

    private static List<String> names(Path file) throws IOException {
        List<String> names = new ArrayList<>();
        Matcher found = Pattern.compile("<string name=\"([a-z_]+)\"").matcher(new String(Files.readAllBytes(file), "UTF-8"));
        while (found.find()) names.add(found.group(1));
        return names;
    }

    /** Everything that the page needs is there, and says what it is. */
    private static void page(Path folder) throws IOException {
        Site site = new Site(name -> Files.newInputStream(folder.resolve(name)));
        same(site.headers.get("Content-Security-Policy").startsWith("default-src 'none'"), true);
        same(site.headers.get("X-Content-Type-Options"), "nosniff");
        same(site.headers.containsKey("Strict-Transport-Security"), false);
        List<Path> files;
        try (Stream<Path> all = Files.walk(folder)) {
            files = all.filter(Files::isRegularFile).collect(Collectors.toList());
        }
        for (Path file : files) {
            String name = folder.relativize(file).toString().replace('\\', '/');
            if (name.equals("_headers") || name.startsWith(".")) continue;
            same(Site.name("/" + name), name);
            same(name + " " + Site.kind(name).equals("application/octet-stream"), name + " " + name.endsWith(".tflite") );
            try (InputStream content = site.open(name)) {
                same(content != null, true);
            }
        }
        same(site.open("nothing.js"), null);
        same(site.open(null), null);
        same(Site.kind("tz_web_bg.wasm"), "application/wasm");
        same(Site.isText("text/javascript") && !Site.isText("application/wasm"), true);
    }
}
