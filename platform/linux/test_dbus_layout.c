/*
 * Regression test for ISS-13: a D-Bus variant whose contained type is a
 * struct must open the struct container before appending its fields.
 * Builds layout and StatusNotifierItem properties with the helpers in
 * platform_linux.c, then parses the resulting messages with libdbus.
 *
 * Run: bash platform/linux/run-dbus-tests.sh
 */
#define _GNU_SOURCE
#include <dbus/dbus.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#ifndef PLATFORM_LINUX_C
#define PLATFORM_LINUX_C "platform_linux.c"
#endif
#include PLATFORM_LINUX_C

static int failures;

static void check(int cond, const char *what) {
    if (cond) {
        printf("ok - %s\n", what);
    } else {
        printf("not ok - %s\n", what);
        failures++;
    }
}

static int iter_type(DBusMessageIter *it) {
    return dbus_message_iter_get_arg_type(it);
}

static int check_prop_dict(DBusMessageIter *dict, const char *expect_label) {
    int entries = 0, labels = 0, enabled = 0, visible = 0;
    if (iter_type(dict) != DBUS_TYPE_ARRAY ||
        dbus_message_iter_get_element_type(dict) != DBUS_TYPE_DICT_ENTRY) {
        return 0;
    }
    DBusMessageIter cur;
    dbus_message_iter_recurse(dict, &cur);
    while (iter_type(&cur) == DBUS_TYPE_DICT_ENTRY) {
        DBusMessageIter entry, var, val;
        const char *key = NULL;
        dbus_message_iter_recurse(&cur, &entry);
        if (iter_type(&entry) != DBUS_TYPE_STRING) return 0;
        dbus_message_iter_get_basic(&entry, &key);
        if (!dbus_message_iter_next(&entry) || iter_type(&entry) != DBUS_TYPE_VARIANT) return 0;
        dbus_message_iter_recurse(&entry, &var);
        val = var;
        entries++;
        if (strcmp(key, "label") == 0) {
            const char *value = NULL;
            if (iter_type(&val) != DBUS_TYPE_STRING) return 0;
            dbus_message_iter_get_basic(&val, &value);
            if (!expect_label || strcmp(value, expect_label) != 0) return 0;
            labels++;
        } else if (strcmp(key, "enabled") == 0 || strcmp(key, "visible") == 0) {
            dbus_bool_t value = FALSE;
            if (iter_type(&val) != DBUS_TYPE_BOOLEAN) return 0;
            dbus_message_iter_get_basic(&val, &value);
            if (!value) return 0;
            if (strcmp(key, "enabled") == 0) enabled++;
            else visible++;
        } else {
            return 0;
        }
        dbus_message_iter_next(&cur);
    }
    if (expect_label) return entries == 3 && labels == 1 && enabled == 1 && visible == 1;
    return entries == 0 && labels == 0 && enabled == 0 && visible == 0;
}

static int check_layout_item(DBusMessageIter *it, int32_t expect_id, const char *expect_label,
                             int32_t child0, int32_t child1) {
    int32_t id = -1;
    if (iter_type(it) != DBUS_TYPE_INT32) return 0;
    dbus_message_iter_get_basic(it, &id);
    if (id != expect_id) return 0;
    if (!dbus_message_iter_next(it) || iter_type(it) != DBUS_TYPE_ARRAY) return 0;
    if (!check_prop_dict(it, expect_label)) return 0;
    if (!dbus_message_iter_next(it) || iter_type(it) != DBUS_TYPE_ARRAY ||
        dbus_message_iter_get_element_type(it) != DBUS_TYPE_VARIANT) {
        return 0;
    }
    DBusMessageIter children;
    dbus_message_iter_recurse(it, &children);
    int count = 0;
    int32_t want_children[2] = {child0, child1};
    const char *want_labels[2] = {"Open fix my embed", "Quit"};
    while (iter_type(&children) == DBUS_TYPE_VARIANT) {
        if (count >= 2) return 0;
        DBusMessageIter var, st;
        dbus_message_iter_recurse(&children, &var);
        if (iter_type(&var) != DBUS_TYPE_STRUCT) return 0;
        dbus_message_iter_recurse(&var, &st);
        if (want_children[count] <= 0) return 0;
        if (!check_layout_item(&st, want_children[count], want_labels[count], 0, 0)) return 0;
        count++;
        dbus_message_iter_next(&children);
    }
    return count == (child0 > 0 ? 2 : 0);
}

static void test_menu_layout(void) {
    printf("# building GetLayout reply with child item variants\n");
    fflush(stdout);
    DBusMessage *msg = dbus_message_new(DBUS_MESSAGE_TYPE_METHOD_RETURN);
    check(msg != NULL, "allocate GetLayout reply");
    if (!msg) return;
    DBusMessageIter it, st;
    uint32_t rev = 1;
    dbus_message_iter_init_append(msg, &it);
    dbus_message_iter_append_basic(&it, DBUS_TYPE_UINT32, &rev);
    dbus_message_iter_open_container(&it, DBUS_TYPE_STRUCT, NULL, &st);
    append_layout(&st, 0, NULL, 1);
    dbus_message_iter_close_container(&it, &st);
    check(strcmp(dbus_message_get_signature(msg), "u(ia{sv}av)") == 0,
          "GetLayout reply signature is u(ia{sv}av)");

    DBusMessageIter root;
    dbus_message_iter_init(msg, &root);
    check(iter_type(&root) == DBUS_TYPE_UINT32, "GetLayout reply starts with revision");
    check(dbus_message_iter_next(&root) && iter_type(&root) == DBUS_TYPE_STRUCT,
          "GetLayout reply contains root layout struct");
    DBusMessageIter rst;
    dbus_message_iter_recurse(&root, &rst);
    check(check_layout_item(&rst, 0, NULL, 1, 2),
          "root layout has items 1 and 2 as (ia{sv}av) variants");

    char *wire = NULL;
    int wire_len = 0;
    check(dbus_message_marshal(msg, &wire, &wire_len),
          "GetLayout reply marshals");
    check(wire && wire_len > 0, "GetLayout wire payload is nonempty");
    dbus_free(wire);
    dbus_message_unref(msg);
}

static int check_pixmap_array(DBusMessageIter *it, int expect_count) {
    if (iter_type(it) != DBUS_TYPE_ARRAY ||
        dbus_message_iter_get_element_type(it) != DBUS_TYPE_STRUCT) return 0;
    DBusMessageIter arr, st, bytes;
    dbus_message_iter_recurse(it, &arr);
    int count = 0;
    while (iter_type(&arr) == DBUS_TYPE_STRUCT) {
        int32_t w = 0, h = 0;
        dbus_message_iter_recurse(&arr, &st);
        if (iter_type(&st) != DBUS_TYPE_INT32) return 0;
        dbus_message_iter_get_basic(&st, &w);
        if (!dbus_message_iter_next(&st) || iter_type(&st) != DBUS_TYPE_INT32) return 0;
        dbus_message_iter_get_basic(&st, &h);
        if (w != 2 || h != 2) return 0;
        if (!dbus_message_iter_next(&st) || iter_type(&st) != DBUS_TYPE_ARRAY ||
            dbus_message_iter_get_element_type(&st) != DBUS_TYPE_BYTE) return 0;
        dbus_message_iter_recurse(&st, &bytes);
        int len = 0;
        const unsigned char *data = NULL;
        dbus_message_iter_get_fixed_array(&bytes, &data, &len);
        if (len != 16) return 0;
        count++;
        dbus_message_iter_next(&arr);
    }
    return count == expect_count;
}

static void test_sni_properties(void) {
    g_has_icon = 1;
    g_icon_w = 2;
    g_icon_h = 2;
    for (int i = 0; i < 16; i++) g_icon[i] = (uint8_t)i;
    snprintf(g_tooltip, sizeof(g_tooltip), "%s", "fix my embed");

    DBusMessage *msg = dbus_message_new(DBUS_MESSAGE_TYPE_SIGNAL);
    check(msg != NULL, "allocate SNI properties message");
    if (!msg) return;
    DBusMessageIter it, dict;
    dbus_message_iter_init_append(msg, &it);
    dbus_message_iter_open_container(&it, DBUS_TYPE_ARRAY, "{sv}", &dict);
    for (size_t i = 0; i < sizeof(sni_props) / sizeof(sni_props[0]); i++) {
        int kind = 0;
        if (sni_prop_kind(sni_props[i], &kind)) append_sni_prop(&dict, sni_props[i], kind);
    }
    dbus_message_iter_close_container(&it, &dict);
    check(strcmp(dbus_message_get_signature(msg), "a{sv}") == 0,
          "SNI properties signature is a{sv}");

    int seen = 0, pixmaps = 0, tooltip = 0;
    DBusMessageIter arr, cur;
    dbus_message_iter_init(msg, &arr);
    dbus_message_iter_recurse(&arr, &cur);
    while (iter_type(&cur) == DBUS_TYPE_DICT_ENTRY) {
        DBusMessageIter entry, var, val;
        const char *key = NULL;
        dbus_message_iter_recurse(&cur, &entry);
        dbus_message_iter_get_basic(&entry, &key);
        dbus_message_iter_next(&entry);
        dbus_message_iter_recurse(&entry, &var);
        val = var;
        seen++;
        if (strcmp(key, "IconPixmap") == 0 || strcmp(key, "OverlayIconPixmap") == 0 ||
            strcmp(key, "AttentionIconPixmap") == 0) {
            int want = strcmp(key, "IconPixmap") == 0 ? 1 : 0;
            if (check_pixmap_array(&val, want)) pixmaps++;
        } else if (strcmp(key, "ToolTip") == 0) {
            const char *icon_name = NULL, *title = NULL, *desc = NULL;
            DBusMessageIter st;
            if (iter_type(&val) == DBUS_TYPE_STRUCT) {
                dbus_message_iter_recurse(&val, &st);
                if (iter_type(&st) == DBUS_TYPE_STRING &&
                    dbus_message_iter_get_arg_type(&st) == DBUS_TYPE_STRING) {
                    dbus_message_iter_get_basic(&st, &icon_name);
                    dbus_message_iter_next(&st);
                    int pix_ok = check_pixmap_array(&st, 1);
                    dbus_message_iter_next(&st);
                    if (pix_ok && iter_type(&st) == DBUS_TYPE_STRING) {
                        dbus_message_iter_get_basic(&st, &title);
                        dbus_message_iter_next(&st);
                        if (iter_type(&st) == DBUS_TYPE_STRING) {
                            dbus_message_iter_get_basic(&st, &desc);
                            if (strcmp(icon_name, "") == 0 &&
                                strcmp(title, "fix my embed") == 0 &&
                                strcmp(desc, "") == 0) tooltip = 1;
                        }
                    }
                }
            }
        }
        dbus_message_iter_next(&cur);
    }
    check(seen == (int)(sizeof(sni_props) / sizeof(sni_props[0])), "all SNI properties present");
    check(pixmaps == 3, "IconPixmap/OverlayIconPixmap/AttentionIconPixmap variants parse");
    check(tooltip == 1, "ToolTip struct variant parses with pixmap and title");
    dbus_message_unref(msg);
}

int main(void) {
    test_menu_layout();
    test_sni_properties();
    if (failures) {
        printf("FAIL %d check(s)\n", failures);
        return 1;
    }
    printf("PASS all checks\n");
    return 0;
}
