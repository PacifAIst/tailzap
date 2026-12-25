// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

package io.github.pacifaist.tailzap;

import android.content.Context;
import android.content.SharedPreferences;
import android.content.res.Configuration;

import java.util.Locale;

/**
 * What the app itself says, outside of its page: in the language that the person has chosen on the page,
 * or else in the one of the phone. The words are in res/values, values-es, values-ja and values-zh.
 */
final class Words {
    private static final String LANGUAGE = "language";

    private Words() {}

    private static SharedPreferences kept(Context context) {
        return context.getSharedPreferences("words", Context.MODE_PRIVATE);
    }

    /** Such as "es". Empty until someone has chosen one. */
    static String language(Context context) {
        return kept(context).getString(LANGUAGE, "");
    }

    static void speak(Context context, String language) {
        kept(context).edit().putString(LANGUAGE, language).apply();
    }

    static String get(Context context, int id) {
        String language = language(context);
        if (language.isEmpty()) return context.getString(id);
        Configuration wish = new Configuration(context.getResources().getConfiguration());
        wish.setLocale(Locale.forLanguageTag(language));
        return context.createConfigurationContext(wish).getString(id);
    }
}
