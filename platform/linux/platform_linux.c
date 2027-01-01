#define _GNU_SOURCE
#include <dbus/dbus.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define QCAP 32
static int g_queue[QCAP];
static int g_qhead, g_qtail;
static DBusConnection *g_conn;
static dbus_uint32_t g_rev = 1;
static uint8_t g_icon[40 * 40 * 4];
static uint32_t g_icon_w = 40, g_icon_h = 40;
static int g_has_icon;
static int g_listen_fd = -1;
static int g_lock_fd = -1;
static char g_name[128];
static int g_watcher_ready;
static char g_watcher_owner[64];
static uint64_t g_last_watch_check_ms;
static char g_tooltip[128] = "fix my embed";
static int g_icon_dirty;
static uint64_t g_last_icon_flush_ms;
static char g_sock_path[600];
static int g_bus_filter;
static int g_match_ok;

#define WATCHER_MATCH "type='signal',sender='org.freedesktop.DBus',interface='org.freedesktop.DBus',member='NameOwnerChanged',arg0='org.kde.StatusNotifierWatcher'"
#define WATCHER_POLL_MS 10000u
#define ICON_FLUSH_MS 100u
#define MAX_ACCEPTS_PER_POLL 8

static uint64_t now_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000u + (uint64_t)ts.tv_nsec / 1000000u;
}

static void push_event(int ev) {
    int next = (g_qtail + 1) % QCAP;
    if (next == g_qhead) return;
    g_queue[g_qtail] = ev;
    g_qtail = next;
}

static int pop_event(void) {
    if (g_qhead == g_qtail) return 0;
    int ev = g_queue[g_qhead];
    g_qhead = (g_qhead + 1) % QCAP;
    return ev;
}

static char *dup_utf8(const uint8_t *s, size_t n) {
    char *out = (char *)malloc(n + 1);
    if (!out) return NULL;
    if (n) memcpy(out, s, n);
    out[n] = 0;
    return out;
}

static void send_reply(DBusConnection *conn, DBusMessage *reply) {
    if (!reply) return;
    dbus_connection_send(conn, reply, NULL);
    dbus_message_unref(reply);
}

static void append_layout(DBusMessageIter *it, int32_t id, const char *label, int with_children);

static void append_item_variant(DBusMessageIter *arr, int32_t id, const char *label) {
    DBusMessageIter var, st;
    dbus_message_iter_open_container(arr, DBUS_TYPE_VARIANT, "(ia{sv}av)", &var);
    dbus_message_iter_open_container(&var, DBUS_TYPE_STRUCT, NULL, &st);
    append_layout(&st, id, label, 0);
    dbus_message_iter_close_container(&var, &st);
    dbus_message_iter_close_container(arr, &var);
}

static void append_bool_prop(DBusMessageIter *dict, const char *key, dbus_bool_t value) {
    DBusMessageIter entry, var;
    dbus_message_iter_open_container(dict, DBUS_TYPE_DICT_ENTRY, NULL, &entry);
    dbus_message_iter_append_basic(&entry, DBUS_TYPE_STRING, &key);
    dbus_message_iter_open_container(&entry, DBUS_TYPE_VARIANT, "b", &var);
    dbus_message_iter_append_basic(&var, DBUS_TYPE_BOOLEAN, &value);
    dbus_message_iter_close_container(&entry, &var);
    dbus_message_iter_close_container(dict, &entry);
}

static void append_string_prop(DBusMessageIter *dict, const char *key, const char *value) {
    DBusMessageIter entry, var;
    dbus_message_iter_open_container(dict, DBUS_TYPE_DICT_ENTRY, NULL, &entry);
    dbus_message_iter_append_basic(&entry, DBUS_TYPE_STRING, &key);
    dbus_message_iter_open_container(&entry, DBUS_TYPE_VARIANT, "s", &var);
    dbus_message_iter_append_basic(&var, DBUS_TYPE_STRING, &value);
    dbus_message_iter_close_container(&entry, &var);
    dbus_message_iter_close_container(dict, &entry);
}

static void append_layout(DBusMessageIter *it, int32_t id, const char *label, int with_children) {
    dbus_message_iter_append_basic(it, DBUS_TYPE_INT32, &id);
    DBusMessageIter dict;
    dbus_message_iter_open_container(it, DBUS_TYPE_ARRAY, "{sv}", &dict);
    if (label) {
        append_string_prop(&dict, "label", label);
        append_bool_prop(&dict, "enabled", TRUE);
        append_bool_prop(&dict, "visible", TRUE);
    }
    dbus_message_iter_close_container(it, &dict);
    DBusMessageIter children;
    dbus_message_iter_open_container(it, DBUS_TYPE_ARRAY, "v", &children);
    if (with_children) {
        append_item_variant(&children, 1, "Open fix my embed");
        append_item_variant(&children, 2, "Quit");
    }
    dbus_message_iter_close_container(it, &children);
}

static void append_pixmaps(DBusMessageIter *it) {
    DBusMessageIter arr;
    dbus_message_iter_open_container(it, DBUS_TYPE_ARRAY, "(iiay)", &arr);
    if (g_has_icon) {
        DBusMessageIter st, bytes;
        int32_t w = (int32_t)g_icon_w, h = (int32_t)g_icon_h;
        dbus_message_iter_open_container(&arr, DBUS_TYPE_STRUCT, NULL, &st);
        dbus_message_iter_append_basic(&st, DBUS_TYPE_INT32, &w);
        dbus_message_iter_append_basic(&st, DBUS_TYPE_INT32, &h);
        dbus_message_iter_open_container(&st, DBUS_TYPE_ARRAY, "y", &bytes);
        int len = (int)(g_icon_w * g_icon_h * 4u);
        const uint8_t *px = g_icon;
        dbus_message_iter_append_fixed_array(&bytes, DBUS_TYPE_BYTE, &px, len);
        dbus_message_iter_close_container(&st, &bytes);
        dbus_message_iter_close_container(&arr, &st);
    }
    dbus_message_iter_close_container(it, &arr);
}

static const char *sni_string_value(const char *key) {
    if (strcmp(key, "Id") == 0) return "fix-my-embed";
    if (strcmp(key, "Title") == 0) return "fix my embed";
    if (strcmp(key, "Status") == 0) return "Active";
    if (strcmp(key, "IconName") == 0) return "";
    if (strcmp(key, "OverlayIconName") == 0) return "";
    if (strcmp(key, "AttentionIconName") == 0) return "";
    return "ApplicationStatus";
}

static void append_sni_prop(DBusMessageIter *dict, const char *key, int kind) {
    DBusMessageIter entry, var;
    dbus_message_iter_open_container(dict, DBUS_TYPE_DICT_ENTRY, NULL, &entry);
    dbus_message_iter_append_basic(&entry, DBUS_TYPE_STRING, &key);
    if (kind == 0) {
        const char *v = sni_string_value(key);
        dbus_message_iter_open_container(&entry, DBUS_TYPE_VARIANT, "s", &var);
        dbus_message_iter_append_basic(&var, DBUS_TYPE_STRING, &v);
        dbus_message_iter_close_container(&entry, &var);
    } else if (kind == 1) {
        dbus_message_iter_open_container(&entry, DBUS_TYPE_VARIANT, "a(iiay)", &var);
        if (strcmp(key, "IconPixmap") == 0) {
            append_pixmaps(&var);
        } else {
            DBusMessageIter arr;
            dbus_message_iter_open_container(&var, DBUS_TYPE_ARRAY, "(iiay)", &arr);
            dbus_message_iter_close_container(&var, &arr);
        }
        dbus_message_iter_close_container(&entry, &var);
    } else if (kind == 2) {
        dbus_bool_t b = FALSE;
        dbus_message_iter_open_container(&entry, DBUS_TYPE_VARIANT, "b", &var);
        dbus_message_iter_append_basic(&var, DBUS_TYPE_BOOLEAN, &b);
        dbus_message_iter_close_container(&entry, &var);
    } else if (kind == 3) {
        const char *v = "/MenuBar";
        dbus_message_iter_open_container(&entry, DBUS_TYPE_VARIANT, "o", &var);
        dbus_message_iter_append_basic(&var, DBUS_TYPE_OBJECT_PATH, &v);
        dbus_message_iter_close_container(&entry, &var);
    } else if (kind == 4) {
        uint32_t wid = 0;
        dbus_message_iter_open_container(&entry, DBUS_TYPE_VARIANT, "u", &var);
        dbus_message_iter_append_basic(&var, DBUS_TYPE_UINT32, &wid);
        dbus_message_iter_close_container(&entry, &var);
    } else if (kind == 5) {
        dbus_message_iter_open_container(&entry, DBUS_TYPE_VARIANT, "(sa(iiay)ss)", &var);
        DBusMessageIter st;
        dbus_message_iter_open_container(&var, DBUS_TYPE_STRUCT, NULL, &st);
        const char *empty = "";
        dbus_message_iter_append_basic(&st, DBUS_TYPE_STRING, &empty);
        append_pixmaps(&st);
        const char *tt = g_tooltip;
        dbus_message_iter_append_basic(&st, DBUS_TYPE_STRING, &tt);
        dbus_message_iter_append_basic(&st, DBUS_TYPE_STRING, &empty);
        dbus_message_iter_close_container(&var, &st);
        dbus_message_iter_close_container(&entry, &var);
    }
    dbus_message_iter_close_container(dict, &entry);
}

static const char *sni_prop_kind(const char *name, int *kind) {
    if (strcmp(name, "Category") == 0) { *kind = 0; return name; }
    if (strcmp(name, "Id") == 0) { *kind = 0; return name; }
    if (strcmp(name, "Title") == 0) { *kind = 0; return name; }
    if (strcmp(name, "Status") == 0) { *kind = 0; return name; }
    if (strcmp(name, "IconName") == 0) { *kind = 0; return name; }
    if (strcmp(name, "OverlayIconName") == 0) { *kind = 0; return name; }
    if (strcmp(name, "AttentionIconName") == 0) { *kind = 0; return name; }
    if (strcmp(name, "IconPixmap") == 0) { *kind = 1; return name; }
    if (strcmp(name, "OverlayIconPixmap") == 0) { *kind = 1; return name; }
    if (strcmp(name, "AttentionIconPixmap") == 0) { *kind = 1; return name; }
    if (strcmp(name, "ItemIsMenu") == 0) { *kind = 2; return name; }
    if (strcmp(name, "Menu") == 0) { *kind = 3; return name; }
    if (strcmp(name, "WindowId") == 0) { *kind = 4; return name; }
    if (strcmp(name, "ToolTip") == 0) { *kind = 5; return name; }
    return NULL;
}

static const char *sni_props[] = {
    "Category", "Id", "Title", "Status", "WindowId", "IconName", "IconPixmap",
    "OverlayIconName", "OverlayIconPixmap", "AttentionIconName", "AttentionIconPixmap",
    "ItemIsMenu", "Menu", "ToolTip"
};

static void send_properties_changed(const char *key, int kind) {
    if (!g_conn) return;
    DBusMessage *sig = dbus_message_new_signal("/StatusNotifierItem", "org.freedesktop.DBus.Properties", "PropertiesChanged");
    if (sig) {
        DBusMessageIter it, dict, inv;
        dbus_message_iter_init_append(sig, &it);
        const char *iface = "org.kde.StatusNotifierItem";
        dbus_message_iter_append_basic(&it, DBUS_TYPE_STRING, &iface);
        dbus_message_iter_open_container(&it, DBUS_TYPE_ARRAY, "{sv}", &dict);
        append_sni_prop(&dict, key, kind);
        dbus_message_iter_close_container(&it, &dict);
        dbus_message_iter_open_container(&it, DBUS_TYPE_ARRAY, "s", &inv);
        dbus_message_iter_close_container(&it, &inv);
        dbus_connection_send(g_conn, sig, NULL);
        dbus_message_unref(sig);
    }
}

static void send_sni_signal(const char *member) {
    if (!g_conn) return;
    DBusMessage *sig = dbus_message_new_signal("/StatusNotifierItem", "org.kde.StatusNotifierItem", member);
    if (sig) {
        dbus_connection_send(g_conn, sig, NULL);
        dbus_message_unref(sig);
    }
    dbus_connection_flush(g_conn);
}

static void send_icon_changed(void) {
    send_properties_changed("IconPixmap", 1);
    send_sni_signal("NewIcon");
}

static void flush_icon(int force) {
    if (!g_conn || !g_icon_dirty) return;
    uint64_t now = now_ms();
    if (!force && g_last_icon_flush_ms && now < g_last_icon_flush_ms + ICON_FLUSH_MS) return;
    g_icon_dirty = 0;
    g_last_icon_flush_ms = now ? now : 1;
    send_icon_changed();
}

static void handle_properties(DBusMessage *msg) {
    const char *iface = NULL, *prop = NULL;
    if (!dbus_message_get_args(msg, NULL, DBUS_TYPE_STRING, &iface, DBUS_TYPE_STRING, &prop, DBUS_TYPE_INVALID)) {
        send_reply(g_conn, dbus_message_new_error(msg, DBUS_ERROR_INVALID_ARGS, "expected interface and property"));
        return;
    }
    int known_iface = strcmp(iface, "org.kde.StatusNotifierItem") == 0 || strcmp(iface, "com.canonical.dbusmenu") == 0;
    int found = 0;
    DBusMessage *reply = dbus_message_new_method_return(msg);
    if (reply) {
        DBusMessageIter it, var;
        dbus_message_iter_init_append(reply, &it);
        if (strcmp(iface, "org.kde.StatusNotifierItem") == 0) {
            int kind = -1;
            if (sni_prop_kind(prop, &kind)) {
                found = 1;
                if (kind == 0) {
                    const char *v = sni_string_value(prop);
                    dbus_message_iter_open_container(&it, DBUS_TYPE_VARIANT, "s", &var);
                    dbus_message_iter_append_basic(&var, DBUS_TYPE_STRING, &v);
                    dbus_message_iter_close_container(&it, &var);
                } else if (kind == 1) {
                    dbus_message_iter_open_container(&it, DBUS_TYPE_VARIANT, "a(iiay)", &var);
                    if (strcmp(prop, "IconPixmap") == 0) {
                        append_pixmaps(&var);
                    } else {
                        DBusMessageIter arr;
                        dbus_message_iter_open_container(&var, DBUS_TYPE_ARRAY, "(iiay)", &arr);
                        dbus_message_iter_close_container(&var, &arr);
                    }
                    dbus_message_iter_close_container(&it, &var);
                } else if (kind == 2) {
                    dbus_bool_t b = FALSE;
                    dbus_message_iter_open_container(&it, DBUS_TYPE_VARIANT, "b", &var);
                    dbus_message_iter_append_basic(&var, DBUS_TYPE_BOOLEAN, &b);
                    dbus_message_iter_close_container(&it, &var);
                } else if (kind == 3) {
                    const char *v = "/MenuBar";
                    dbus_message_iter_open_container(&it, DBUS_TYPE_VARIANT, "o", &var);
                    dbus_message_iter_append_basic(&var, DBUS_TYPE_OBJECT_PATH, &v);
                    dbus_message_iter_close_container(&it, &var);
                } else if (kind == 4) {
                    uint32_t wid = 0;
                    dbus_message_iter_open_container(&it, DBUS_TYPE_VARIANT, "u", &var);
                    dbus_message_iter_append_basic(&var, DBUS_TYPE_UINT32, &wid);
                    dbus_message_iter_close_container(&it, &var);
                } else if (kind == 5) {
                    dbus_message_iter_open_container(&it, DBUS_TYPE_VARIANT, "(sa(iiay)ss)", &var);
                    DBusMessageIter st;
                    dbus_message_iter_open_container(&var, DBUS_TYPE_STRUCT, NULL, &st);
                    const char *empty = "";
                    dbus_message_iter_append_basic(&st, DBUS_TYPE_STRING, &empty);
                    append_pixmaps(&st);
                    const char *tt = g_tooltip;
                    dbus_message_iter_append_basic(&st, DBUS_TYPE_STRING, &tt);
                    dbus_message_iter_append_basic(&st, DBUS_TYPE_STRING, &empty);
                    dbus_message_iter_close_container(&var, &st);
                    dbus_message_iter_close_container(&it, &var);
                }
            }
        } else if (strcmp(iface, "com.canonical.dbusmenu") == 0) {
            if (strcmp(prop, "Version") == 0) {
                found = 1;
                uint32_t v = 3;
                dbus_message_iter_open_container(&it, DBUS_TYPE_VARIANT, "u", &var);
                dbus_message_iter_append_basic(&var, DBUS_TYPE_UINT32, &v);
                dbus_message_iter_close_container(&it, &var);
            } else if (strcmp(prop, "TextDirection") == 0) {
                found = 1;
                const char *v = "ltr";
                dbus_message_iter_open_container(&it, DBUS_TYPE_VARIANT, "s", &var);
                dbus_message_iter_append_basic(&var, DBUS_TYPE_STRING, &v);
                dbus_message_iter_close_container(&it, &var);
            } else if (strcmp(prop, "Status") == 0) {
                found = 1;
                const char *v = "normal";
                dbus_message_iter_open_container(&it, DBUS_TYPE_VARIANT, "s", &var);
                dbus_message_iter_append_basic(&var, DBUS_TYPE_STRING, &v);
                dbus_message_iter_close_container(&it, &var);
            }
        }
    }
    if (found) {
        send_reply(g_conn, reply);
        return;
    }
    if (reply) dbus_message_unref(reply);
    const char *err = known_iface ? DBUS_ERROR_UNKNOWN_PROPERTY : DBUS_ERROR_UNKNOWN_INTERFACE;
    send_reply(g_conn, dbus_message_new_error(msg, err, known_iface ? "unknown property" : "unknown interface"));
}

static void handle_get_all(DBusMessage *msg, const char *iface) {
    DBusMessage *reply = dbus_message_new_method_return(msg);
    if (!reply) return;
    DBusMessageIter it, dict;
    dbus_message_iter_init_append(reply, &it);
    dbus_message_iter_open_container(&it, DBUS_TYPE_ARRAY, "{sv}", &dict);
    if (strcmp(iface, "org.kde.StatusNotifierItem") == 0) {
        for (size_t i = 0; i < sizeof(sni_props) / sizeof(sni_props[0]); i++) {
            int kind = 0;
            if (sni_prop_kind(sni_props[i], &kind)) append_sni_prop(&dict, sni_props[i], kind);
        }
    } else if (strcmp(iface, "com.canonical.dbusmenu") == 0) {
        DBusMessageIter entry, var;
        const char *k = "Version";
        uint32_t v = 3;
        dbus_message_iter_open_container(&dict, DBUS_TYPE_DICT_ENTRY, NULL, &entry);
        dbus_message_iter_append_basic(&entry, DBUS_TYPE_STRING, &k);
        dbus_message_iter_open_container(&entry, DBUS_TYPE_VARIANT, "u", &var);
        dbus_message_iter_append_basic(&var, DBUS_TYPE_UINT32, &v);
        dbus_message_iter_close_container(&entry, &var);
        dbus_message_iter_close_container(&dict, &entry);
    }
    dbus_message_iter_close_container(&it, &dict);
    send_reply(g_conn, reply);
}

static void handle_sni_method(DBusMessage *msg) {
    const char *name = dbus_message_get_member(msg);
    if (name && strcmp(name, "Activate") == 0) push_event(1);
    else if (name && (strcmp(name, "SecondaryActivate") == 0 || strcmp(name, "ContextMenu") == 0)) push_event(2);
    send_reply(g_conn, dbus_message_new_method_return(msg));
}

static void handle_menu_method(DBusMessage *msg) {
    const char *name = dbus_message_get_member(msg);
    if (!name) name = "";
    DBusMessage *reply = NULL;
    if (strcmp(name, "GetLayout") == 0) {
        int32_t parent = 0, depth = 0;
        dbus_message_get_args(msg, NULL, DBUS_TYPE_INT32, &parent, DBUS_TYPE_INT32, &depth, DBUS_TYPE_INVALID);
        reply = dbus_message_new_method_return(msg);
        if (reply) {
            DBusMessageIter it, st;
            dbus_message_iter_init_append(reply, &it);
            dbus_message_iter_append_basic(&it, DBUS_TYPE_UINT32, &g_rev);
            dbus_message_iter_open_container(&it, DBUS_TYPE_STRUCT, NULL, &st);
            if (parent == 0) append_layout(&st, 0, NULL, 1);
            else if (parent == 1) append_layout(&st, 1, "Open fix my embed", 0);
            else append_layout(&st, 2, "Quit", 0);
            dbus_message_iter_close_container(&it, &st);
        }
    } else if (strcmp(name, "GetGroupProperties") == 0) {
        reply = dbus_message_new_method_return(msg);
        if (reply) {
            DBusMessageIter it, arr;
            dbus_message_iter_init_append(reply, &it);
            dbus_message_iter_open_container(&it, DBUS_TYPE_ARRAY, "(ia{sv})", &arr);
            int32_t ids[2] = {1, 2};
            const char *labels[2] = {"Open fix my embed", "Quit"};
            for (int i = 0; i < 2; i++) {
                DBusMessageIter st, dict, entry, var;
                dbus_message_iter_open_container(&arr, DBUS_TYPE_STRUCT, NULL, &st);
                dbus_message_iter_append_basic(&st, DBUS_TYPE_INT32, &ids[i]);
                dbus_message_iter_open_container(&st, DBUS_TYPE_ARRAY, "{sv}", &dict);
                const char *k = "label";
                dbus_message_iter_open_container(&dict, DBUS_TYPE_DICT_ENTRY, NULL, &entry);
                dbus_message_iter_append_basic(&entry, DBUS_TYPE_STRING, &k);
                dbus_message_iter_open_container(&entry, DBUS_TYPE_VARIANT, "s", &var);
                dbus_message_iter_append_basic(&var, DBUS_TYPE_STRING, &labels[i]);
                dbus_message_iter_close_container(&entry, &var);
                dbus_message_iter_close_container(&dict, &entry);
                dbus_message_iter_close_container(&st, &dict);
                dbus_message_iter_close_container(&arr, &st);
            }
            dbus_message_iter_close_container(&it, &arr);
        }
    } else if (strcmp(name, "Event") == 0) {
        int32_t id = 0;
        const char *ev = NULL;
        DBusMessageIter it;
        if (dbus_message_iter_init(msg, &it) && dbus_message_iter_get_arg_type(&it) == DBUS_TYPE_INT32) {
            dbus_message_iter_get_basic(&it, &id);
            dbus_message_iter_next(&it);
            if (dbus_message_iter_get_arg_type(&it) == DBUS_TYPE_STRING) {
                dbus_message_iter_get_basic(&it, &ev);
                if (ev && strcmp(ev, "clicked") == 0) {
                    if (id == 1) push_event(2);
                    else if (id == 2) push_event(3);
                }
            }
        }
        reply = dbus_message_new_method_return(msg);
    } else if (strcmp(name, "EventGroup") == 0 || strcmp(name, "AboutToShow") == 0 || strcmp(name, "AboutToShowGroup") == 0) {
        reply = dbus_message_new_method_return(msg);
        if (reply && strcmp(name, "AboutToShow") == 0) {
            DBusMessageIter it;
            dbus_bool_t b = FALSE;
            dbus_message_iter_init_append(reply, &it);
            dbus_message_iter_append_basic(&it, DBUS_TYPE_BOOLEAN, &b);
        }
    } else {
        reply = dbus_message_new_error(msg, DBUS_ERROR_UNKNOWN_METHOD, "unknown menu method");
    }
    send_reply(g_conn, reply);
}

static DBusHandlerResult bus_filter(DBusConnection *conn, DBusMessage *msg, void *ud) {
    (void)conn;
    (void)ud;
    if (dbus_message_is_signal(msg, "org.freedesktop.DBus", "NameOwnerChanged")) {
        const char *name = NULL, *old_owner = NULL, *new_owner = NULL;
        if (dbus_message_get_args(msg, NULL, DBUS_TYPE_STRING, &name, DBUS_TYPE_STRING, &old_owner,
                                  DBUS_TYPE_STRING, &new_owner, DBUS_TYPE_INVALID) &&
            name && strcmp(name, "org.kde.StatusNotifierWatcher") == 0) {
            g_watcher_ready = 0;
            g_watcher_owner[0] = 0;
            g_last_watch_check_ms = 0;
            return DBUS_HANDLER_RESULT_HANDLED;
        }
    }
    return DBUS_HANDLER_RESULT_NOT_YET_HANDLED;
}

static DBusHandlerResult msg_filter(DBusConnection *conn, DBusMessage *msg, void *ud) {
    (void)ud;
    if (dbus_message_is_method_call(msg, "org.freedesktop.DBus.Properties", "Get")) {
        handle_properties(msg);
        return DBUS_HANDLER_RESULT_HANDLED;
    }
    if (dbus_message_is_method_call(msg, "org.freedesktop.DBus.Properties", "GetAll")) {
        const char *iface = NULL;
        dbus_message_get_args(msg, NULL, DBUS_TYPE_STRING, &iface, DBUS_TYPE_INVALID);
        handle_get_all(msg, iface ? iface : "");
        return DBUS_HANDLER_RESULT_HANDLED;
    }
    if (dbus_message_is_method_call(msg, "org.freedesktop.DBus.Properties", "Set")) {
        send_reply(conn, dbus_message_new_method_return(msg));
        return DBUS_HANDLER_RESULT_HANDLED;
    }
    if (dbus_message_is_method_call(msg, "org.freedesktop.DBus.Introspectable", "Introspect")) {
        const char *xml = "<node></node>";
        DBusMessage *reply = dbus_message_new_method_return(msg);
        if (reply) {
            DBusMessageIter it;
            dbus_message_iter_init_append(reply, &it);
            dbus_message_iter_append_basic(&it, DBUS_TYPE_STRING, &xml);
        }
        send_reply(conn, reply);
        return DBUS_HANDLER_RESULT_HANDLED;
    }
    if (dbus_message_is_method_call(msg, "org.freedesktop.DBus.Peer", "Ping")) {
        send_reply(conn, dbus_message_new_method_return(msg));
        return DBUS_HANDLER_RESULT_HANDLED;
    }
    if (dbus_message_get_type(msg) == DBUS_MESSAGE_TYPE_METHOD_CALL) {
        const char *iface = dbus_message_get_interface(msg);
        if (iface && strcmp(iface, "org.kde.StatusNotifierItem") == 0) {
            handle_sni_method(msg);
            return DBUS_HANDLER_RESULT_HANDLED;
        }
        if (iface && strcmp(iface, "com.canonical.dbusmenu") == 0) {
            handle_menu_method(msg);
            return DBUS_HANDLER_RESULT_HANDLED;
        }
    }
    return DBUS_HANDLER_RESULT_NOT_YET_HANDLED;
}

static int register_watcher(void) {
    if (!g_conn) return 0;
    DBusMessage *m = dbus_message_new_method_call("org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher", "org.kde.StatusNotifierWatcher", "RegisterStatusNotifierItem");
    if (!m) return 0;
    const char *name = g_name;
    dbus_message_append_args(m, DBUS_TYPE_STRING, &name, DBUS_TYPE_INVALID);
    DBusError err;
    dbus_error_init(&err);
    DBusMessage *r = dbus_connection_send_with_reply_and_block(g_conn, m, 1000, &err);
    int ok = r != NULL;
    if (r) dbus_message_unref(r);
    if (dbus_error_is_set(&err)) { dbus_error_free(&err); ok = 0; }
    dbus_message_unref(m);
    return ok;
}

static int watcher_owner(char *out, size_t cap) {
    if (!g_conn) return 0;
    DBusMessage *m = dbus_message_new_method_call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "GetNameOwner");
    if (!m) return 0;
    const char *name = "org.kde.StatusNotifierWatcher";
    dbus_message_append_args(m, DBUS_TYPE_STRING, &name, DBUS_TYPE_INVALID);
    DBusError err;
    dbus_error_init(&err);
    DBusMessage *r = dbus_connection_send_with_reply_and_block(g_conn, m, 1000, &err);
    int ok = 0;
    if (r && dbus_message_get_type(r) == DBUS_MESSAGE_TYPE_METHOD_RETURN) {
        const char *s = NULL;
        if (dbus_message_get_args(r, NULL, DBUS_TYPE_STRING, &s, DBUS_TYPE_INVALID) && s) {
            snprintf(out, cap, "%s", s);
            ok = 1;
        }
    }
    if (r) dbus_message_unref(r);
    if (dbus_error_is_set(&err)) dbus_error_free(&err);
    dbus_message_unref(m);
    return ok;
}

// Watchers often appear after login apps or restart with the panel; register again when that happens.
static void refresh_watcher(int force, int notify) {
    if (!g_conn) return;
    uint64_t now = now_ms();
    uint64_t interval = (g_bus_filter && g_match_ok) ? WATCHER_POLL_MS : 1000u;
    if (!force && now < g_last_watch_check_ms + interval) return;
    g_last_watch_check_ms = now;
    char owner[64];
    if (!watcher_owner(owner, sizeof(owner))) {
        g_watcher_ready = 0;
        g_watcher_owner[0] = 0;
        return;
    }
    if (strcmp(owner, g_watcher_owner) != 0) {
        g_watcher_ready = 0;
        g_watcher_owner[0] = 0;
    }
    if (!g_watcher_ready && register_watcher()) {
        g_watcher_ready = 1;
        snprintf(g_watcher_owner, sizeof(g_watcher_owner), "%s", owner);
        if (notify) push_event(4);
    }
}

int32_t fme_plat_tray_init(void) {
    if (g_conn) return g_watcher_ready;
    DBusError err;
    dbus_error_init(&err);
    dbus_threads_init_default();
    g_conn = dbus_bus_get(DBUS_BUS_SESSION, &err);
    if (!g_conn || dbus_error_is_set(&err)) {
        if (dbus_error_is_set(&err)) dbus_error_free(&err);
        if (g_conn) { dbus_connection_unref(g_conn); g_conn = NULL; }
        return 0;
    }
    dbus_connection_set_exit_on_disconnect(g_conn, FALSE);
    snprintf(g_name, sizeof(g_name), "org.kde.StatusNotifierItem-%d-1", (int)getpid());
    dbus_bus_request_name(g_conn, g_name, DBUS_NAME_FLAG_DO_NOT_QUEUE, &err);
    if (dbus_error_is_set(&err)) {
        dbus_error_free(&err);
        dbus_connection_unref(g_conn);
        g_conn = NULL;
        return 0;
    }
    static DBusObjectPathVTable vt = { .message_function = msg_filter };
    dbus_connection_register_object_path(g_conn, "/StatusNotifierItem", &vt, NULL);
    dbus_connection_register_object_path(g_conn, "/MenuBar", &vt, NULL);
    g_match_ok = 0;
    dbus_bus_add_match(g_conn, WATCHER_MATCH, &err);
    if (dbus_error_is_set(&err)) dbus_error_free(&err); else g_match_ok = 1;
    g_bus_filter = dbus_connection_add_filter(g_conn, bus_filter, NULL, NULL) ? 1 : 0;
    g_watcher_ready = 0;
    g_watcher_owner[0] = 0;
    g_last_watch_check_ms = 0;
    g_icon_dirty = 0;
    g_last_icon_flush_ms = 0;
    refresh_watcher(1, 0);
    return g_watcher_ready;
}

int32_t fme_plat_tray_set_icon(const uint8_t *rgba, size_t len, uint32_t w, uint32_t h) {
    if (!rgba || w == 0 || h == 0 || w > 256 || h > 256 || len < (size_t)w * h * 4) return 0;
    if ((size_t)w * h * 4 > sizeof(g_icon)) return 0;
    g_icon_w = w;
    g_icon_h = h;
    size_t px = (size_t)w * h;
    for (size_t i = 0; i < px; i++) {
        uint8_t r = rgba[i * 4], g = rgba[i * 4 + 1], b = rgba[i * 4 + 2], a = rgba[i * 4 + 3];
        g_icon[i * 4 + 0] = a;
        g_icon[i * 4 + 1] = r;
        g_icon[i * 4 + 2] = g;
        g_icon[i * 4 + 3] = b;
    }
    int first = !g_has_icon;
    g_has_icon = 1;
    g_icon_dirty = 1;
    flush_icon(first);
    return 1;
}

int32_t fme_plat_tray_set_tooltip(const uint8_t *text, size_t n) {
    if (!text || n == 0) return 0;
    size_t k = n < sizeof(g_tooltip) - 1 ? n : sizeof(g_tooltip) - 1;
    memcpy(g_tooltip, text, k);
    g_tooltip[k] = 0;
    send_properties_changed("ToolTip", 5);
    send_sni_signal("NewToolTip");
    return 1;
}

static void poll_listener(void) {
    if (g_listen_fd < 0) return;
    for (int accepted = 0; accepted < MAX_ACCEPTS_PER_POLL; accepted++) {
        int fd = accept4(g_listen_fd, NULL, NULL, SOCK_NONBLOCK | SOCK_CLOEXEC);
        if (fd < 0) {
            if (errno == EINTR) continue;
            break;
        }
        struct pollfd pfd = { .fd = fd, .events = POLLIN, .revents = 0 };
        char buf[32];
        ssize_t n = -1;
        if (poll(&pfd, 1, 100) > 0) n = recv(fd, buf, sizeof(buf), MSG_DONTWAIT);
        close(fd);
        if (n > 0) push_event(2);
    }
}

int32_t fme_plat_tray_poll(void) {
    if (g_conn) {
        dbus_connection_read_write_dispatch(g_conn, 0);
        refresh_watcher(0, 1);
        flush_icon(0);
    }
    poll_listener();
    return pop_event();
}

void fme_plat_tray_destroy(void) {
    if (g_conn) {
        DBusError err;
        dbus_error_init(&err);
        dbus_bus_remove_match(g_conn, WATCHER_MATCH, &err);
        if (dbus_error_is_set(&err)) dbus_error_free(&err);
        if (g_bus_filter) dbus_connection_remove_filter(g_conn, bus_filter, NULL);
        g_bus_filter = 0;
        g_match_ok = 0;
        dbus_connection_unregister_object_path(g_conn, "/StatusNotifierItem");
        dbus_connection_unregister_object_path(g_conn, "/MenuBar");
        dbus_connection_unref(g_conn);
        g_conn = NULL;
    }
    if (g_listen_fd >= 0) {
        close(g_listen_fd);
        g_listen_fd = -1;
    }
    if (g_sock_path[0]) {
        unlink(g_sock_path);
        g_sock_path[0] = 0;
    }
    if (g_lock_fd >= 0) {
        close(g_lock_fd);
        g_lock_fd = -1;
    }
    g_watcher_ready = 0;
    g_watcher_owner[0] = 0;
    g_last_watch_check_ms = 0;
    g_icon_dirty = 0;
    g_last_icon_flush_ms = 0;
}

static const char *runtime_dir(void) {
    const char *r = getenv("XDG_RUNTIME_DIR");
    if (r && r[0]) return r;
    return "/tmp";
}

int32_t fme_plat_single_instance(void) {
    uid_t uid = getuid();
    char lock_path[512], sock_path[600];
    snprintf(lock_path, sizeof(lock_path), "%s/fix-my-embed-%u.lock", runtime_dir(), (unsigned)uid);
    snprintf(sock_path, sizeof(sock_path), "%s/fix-my-embed-%u.sock", runtime_dir(), (unsigned)uid);
    int lfd = open(lock_path, O_CREAT | O_RDWR | O_CLOEXEC, 0600);
    if (lfd >= 0) {
        if (flock(lfd, LOCK_EX | LOCK_NB) != 0) {
            close(lfd);
            for (int i = 0; i < 20; i++) {
                int s = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
                if (s >= 0) {
                    struct sockaddr_un sa;
                    memset(&sa, 0, sizeof(sa));
                    sa.sun_family = AF_UNIX;
                    snprintf(sa.sun_path, sizeof(sa.sun_path), "%s", sock_path);
                    if (connect(s, (struct sockaddr *)&sa, sizeof(sa)) == 0) {
                        ssize_t w = write(s, "show", 4);
                        (void)w;
                        close(s);
                        return 0;
                    }
                    close(s);
                }
                struct timespec ts = {0, 50000000};
                nanosleep(&ts, NULL);
            }
            return 0;
        }
        g_lock_fd = lfd;
    }
    unlink(sock_path);
    int s = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC | SOCK_NONBLOCK, 0);
    if (s >= 0) {
        struct sockaddr_un sa;
        memset(&sa, 0, sizeof(sa));
        sa.sun_family = AF_UNIX;
        snprintf(sa.sun_path, sizeof(sa.sun_path), "%s", sock_path);
        if (bind(s, (struct sockaddr *)&sa, sizeof(sa)) == 0) {
            snprintf(g_sock_path, sizeof(g_sock_path), "%s", sock_path);
            if (listen(s, 8) == 0) {
                g_listen_fd = s;
            } else {
                close(s);
                unlink(g_sock_path);
                g_sock_path[0] = 0;
            }
        } else {
            close(s);
        }
    }
    return 1;
}

int32_t fme_plat_message(const uint8_t *title, size_t tn, const uint8_t *text, size_t xn, int32_t kind) {
    char *wt = dup_utf8(title, tn);
    char *wx = dup_utf8(text, xn);
    if (!wt || !wx) { free(wt); free(wx); return 0; }
    const char *prog = NULL;
    char *args[12];
    int k = 0;
    if (kind == 1 || kind == 2) {
        if (access("/usr/bin/zenity", X_OK) == 0) {
            prog = "/usr/bin/zenity";
            args[k++] = "zenity";
            args[k++] = "--question";
            args[k++] = "--title"; args[k++] = wt;
            args[k++] = "--text"; args[k++] = wx;
            args[k++] = "--ok-label=Yes";
            args[k++] = "--cancel-label=No";
        } else if (access("/usr/bin/kdialog", X_OK) == 0) {
            prog = "/usr/bin/kdialog";
            args[k++] = "kdialog";
            args[k++] = "--title"; args[k++] = wt;
            args[k++] = "--yesno"; args[k++] = wx;
        }
    } else {
        if (access("/usr/bin/zenity", X_OK) == 0) {
            prog = "/usr/bin/zenity";
            args[k++] = "zenity";
            const char *mode = kind == 3 ? "--error" : "--info";
            args[k++] = (char *)mode;
            args[k++] = "--title"; args[k++] = wt;
            args[k++] = "--text"; args[k++] = wx;
        } else if (access("/usr/bin/kdialog", X_OK) == 0) {
            prog = "/usr/bin/kdialog";
            args[k++] = "kdialog";
            args[k++] = "--title"; args[k++] = wt;
            const char *mode = kind == 3 ? "--error" : "--msgbox";
            args[k++] = (char *)mode;
            args[k++] = wx;
        }
    }
    int result = 0;
    if (prog) {
        args[k] = NULL;
        pid_t pid = fork();
        if (pid == 0) {
            execv(prog, args);
            _exit(127);
        } else if (pid > 0) {
            int st = 0;
            waitpid(pid, &st, 0);
            if (WIFEXITED(st) && WEXITSTATUS(st) == 0) result = 1;
            else if (kind == 1 || kind == 2) result = 2;
        }
    }
    free(wt);
    free(wx);
    return result;
}

int32_t fme_plat_create_shortcut(const uint8_t *lnk, size_t ln, const uint8_t *target, size_t tn,
                                  const uint8_t *args, size_t an, const uint8_t *cwd, size_t cn,
                                  const uint8_t *desc, size_t dn) {
    (void)cwd; (void)cn; (void)desc; (void)dn;
    char *p = dup_utf8(lnk, ln);
    char *t = dup_utf8(target, tn);
    char *a = dup_utf8(args, an);
    if (!p || !t || !a) { free(p); free(t); free(a); return 0; }
    FILE *f = fopen(p, "wb");
    int ok = 0;
    if (f) {
        fprintf(f, "[Desktop Entry]\nType=Application\nName=fix my embed\nExec=\"%s\" %s\nTerminal=false\nCategories=Utility;\n", t, a);
        ok = fclose(f) == 0 ? 1 : 0;
    }
    free(p); free(t); free(a);
    return ok;
}

int32_t fme_plat_replace_file(const uint8_t *new_path, size_t nn, const uint8_t *target, size_t tn) {
    char *np = dup_utf8(new_path, nn);
    char *tp = dup_utf8(target, tn);
    if (!np || !tp) { free(np); free(tp); return 0; }
    size_t tlen = strlen(tp);
    if (tlen > SIZE_MAX - 5) { free(np); free(tp); return 0; }
    char *old = (char *)malloc(tlen + 5);
    if (!old) { free(np); free(tp); return 0; }
    memcpy(old, tp, tlen);
    memcpy(old + tlen, ".old", 5);
    unlink(old);
    int had = (access(tp, F_OK) == 0);
    if (had && rename(tp, old) != 0) { free(old); free(np); free(tp); return 0; }
    if (rename(np, tp) != 0) {
        if (had) rename(old, tp);
        free(old);
        free(np); free(tp);
        return 0;
    }
    chmod(tp, 0755);
    if (had) unlink(old);
    free(old);
    free(np); free(tp);
    return 1;
}

int32_t fme_plat_chmod_exec(const uint8_t *path, size_t n) {
    char *p = dup_utf8(path, n);
    if (!p) return 0;
    int ok = chmod(p, 0755) == 0 ? 1 : 0;
    free(p);
    return ok;
}

int32_t fme_plat_wait_pid(uint32_t pid, uint32_t timeout_ms) {
    if (pid == 0) return 1;
    uint64_t waited = 0;
    while (waited <= timeout_ms) {
        if (kill((pid_t)pid, 0) != 0 && errno == ESRCH) return 1;
        struct timespec ts = {0, 20000000};
        nanosleep(&ts, NULL);
        waited += 20;
    }
    return 0;
}

void fme_plat_delete_later(const uint8_t *path, size_t n) {
    char *p = dup_utf8(path, n);
    if (!p) return;
    pid_t pid = fork();
    if (pid == 0) {
        setsid();
        struct timespec ts = {1, 0};
        nanosleep(&ts, NULL);
        execl("/bin/rm", "rm", "-rf", "--", p, (char *)NULL);
        _exit(127);
    }
    free(p);
}

int32_t fme_plat_reduced_motion(void) { return 0; }

int32_t fme_plat_activate_window(void) { return 0; }

int32_t fme_plat_clear_backdrop(void) { return 0; }

int32_t fme_plat_has_overlay(void) { return 0; }

int32_t fme_plat_request_quit(void) { return 0; }

int32_t fme_plat_prefer_software(void) { return 1; }

int32_t fme_plat_overlay_extract(const uint8_t *target, size_t tn) { (void)target; (void)tn; return 0; }

int32_t fme_plat_clipboard_write(const uint8_t *utf8, size_t len) { (void)utf8; (void)len; return 0; }

uint32_t fme_plat_clipboard_read(uint8_t *out, size_t cap) { (void)out; (void)cap; return 0u; }

int32_t fme_plat_panel_origin(float w, float h, float *out, size_t out_len) { (void)w; (void)h; (void)out; (void)out_len; return 0; }
