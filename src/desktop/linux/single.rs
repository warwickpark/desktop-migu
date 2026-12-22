//! One pet at a time. Opening the app again would otherwise add another.
use crate::strings::APP_ID;
use zbus::{
    Error,
    blocking::{Connection, connection},
    fdo::RequestNameFlags,
};

/// Owns the app's name on the session bus until it is dropped.
pub struct Instance(#[allow(dead_code)] Option<Connection>);

/// `None` if she is already here. Without a session bus, nobody can tell.
pub fn claim() -> Option<Instance> {
    let Ok(connection) = connection::Builder::session().and_then(|b| b.build()) else {
        return Some(Instance(None));
    };
    match connection.request_name_with_flags(APP_ID, RequestNameFlags::DoNotQueue.into()) {
        Err(Error::NameTaken) => None,
        _ => Some(Instance(Some(connection))),
    }
}
