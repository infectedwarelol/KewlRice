use gio::prelude::*;
use gio::{BusType, DBusCallFlags, DBusConnection, DBusSignalFlags, SignalSubscriptionId};
use glib::{Variant, VariantTy};

const BUS_PREFIX: &str = "org.mpris.MediaPlayer2.";
const OBJECT_PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER_INTERFACE: &str = "org.mpris.MediaPlayer2.Player";
const PROPERTIES_INTERFACE: &str = "org.freedesktop.DBus.Properties";
const CALL_TIMEOUT_MS: i32 = 2000;

pub struct Player {
    connection: DBusConnection,
    bus_name: String,
}

pub fn session() -> Option<DBusConnection> {
    gio::bus_get_sync(BusType::Session, None::<&gio::Cancellable>).ok()
}

pub fn list_players(connection: &DBusConnection) -> Vec<String> {
    let reply = connection.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "ListNames",
        None,
        Some(VariantTy::new("(as)").unwrap_or(VariantTy::ANY)),
        DBusCallFlags::NONE,
        CALL_TIMEOUT_MS,
        None::<&gio::Cancellable>,
    );
    let Ok(reply) = reply else {
        return Vec::new();
    };
    reply
        .child_value(0)
        .get::<Vec<String>>()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|name| name.strip_prefix(BUS_PREFIX).map(str::to_owned))
        .collect()
}

fn lookup(dictionary: &Variant, key: &str) -> Option<Variant> {
    glib::VariantDict::new(Some(dictionary)).lookup_value(key, None)
}

fn format_variant(value: &Variant) -> String {
    if let Some(text) = value.str() {
        return text.to_owned();
    }
    if let Some(items) = value.get::<Vec<String>>() {
        return items.join(", ");
    }
    if let Some(number) = value.get::<i64>() {
        return number.to_string();
    }
    if let Some(number) = value.get::<u64>() {
        return number.to_string();
    }
    if let Some(number) = value.get::<i32>() {
        return number.to_string();
    }
    if let Some(number) = value.get::<u32>() {
        return number.to_string();
    }
    if let Some(number) = value.get::<f64>() {
        return number.to_string();
    }
    if let Some(state) = value.get::<bool>() {
        return state.to_string();
    }
    if let Some(inner) = value.as_variant() {
        return format_variant(&inner);
    }
    value.print(false).to_string()
}

impl Player {
    pub fn new(connection: &DBusConnection, name: &str) -> Self {
        Player {
            connection: connection.clone(),
            bus_name: format!("{BUS_PREFIX}{name}"),
        }
    }

    fn property(&self, name: &str) -> Option<Variant> {
        let reply = self
            .connection
            .call_sync(
                Some(&self.bus_name),
                OBJECT_PATH,
                PROPERTIES_INTERFACE,
                "Get",
                Some(&(PLAYER_INTERFACE, name).to_variant()),
                None,
                DBusCallFlags::NONE,
                CALL_TIMEOUT_MS,
                None::<&gio::Cancellable>,
            )
            .ok()?;
        reply.child_value(0).as_variant()
    }

    fn call(&self, method: &str, arguments: Option<&Variant>) {
        let _ = self.connection.call_sync(
            Some(&self.bus_name),
            OBJECT_PATH,
            PLAYER_INTERFACE,
            method,
            arguments,
            None,
            DBusCallFlags::NONE,
            CALL_TIMEOUT_MS,
            None::<&gio::Cancellable>,
        );
    }

    fn metadata(&self) -> Option<Variant> {
        self.property("Metadata")
    }

    pub fn metadata_value(&self, key: &str) -> String {
        self.metadata()
            .and_then(|metadata| lookup(&metadata, key))
            .map(|value| format_variant(&value))
            .unwrap_or_default()
    }

    pub fn is_playing(&self) -> bool {
        self.property("PlaybackStatus")
            .and_then(|status| status.str().map(str::to_owned))
            .is_some_and(|status| status == "Playing")
    }

    pub fn position(&self) -> i64 {
        self.property("Position")
            .and_then(|position| position.get::<i64>())
            .unwrap_or(0)
    }

    pub fn set_position(&self, position: i64) {
        let track = self
            .metadata()
            .and_then(|metadata| lookup(&metadata, "mpris:trackid"))
            .and_then(|track| track.get::<glib::variant::ObjectPath>());
        if let Some(track) = track {
            self.call("SetPosition", Some(&(track, position).to_variant()));
        }
    }

    pub fn play_pause(&self) {
        self.call("PlayPause", None);
    }

    pub fn next(&self) {
        self.call("Next", None);
    }

    pub fn previous(&self) {
        self.call("Previous", None);
    }

    pub fn watch(&self, on_change: impl Fn(bool, bool) + 'static) -> SignalSubscriptionId {
        self.connection.signal_subscribe(
            Some(&self.bus_name),
            Some(PROPERTIES_INTERFACE),
            Some("PropertiesChanged"),
            Some(OBJECT_PATH),
            None,
            DBusSignalFlags::NONE,
            move |_, _, _, _, _, parameters| {
                let changed = parameters.child_value(1);
                let metadata = lookup(&changed, "Metadata").is_some();
                let status = lookup(&changed, "PlaybackStatus").is_some();
                on_change(metadata, status);
            },
        )
    }

    pub fn unwatch(&self, subscription: SignalSubscriptionId) {
        #[allow(deprecated)]
        self.connection.signal_unsubscribe(subscription);
    }
}

pub fn watch_players(
    connection: &DBusConnection,
    on_change: impl Fn() + 'static,
) -> SignalSubscriptionId {
    connection.signal_subscribe(
        Some("org.freedesktop.DBus"),
        Some("org.freedesktop.DBus"),
        Some("NameOwnerChanged"),
        Some("/org/freedesktop/DBus"),
        None,
        DBusSignalFlags::NONE,
        move |_, _, _, _, _, parameters| {
            let name = parameters.child_value(0);
            if name.str().is_some_and(|name| name.starts_with(BUS_PREFIX)) {
                on_change();
            }
        },
    )
}
