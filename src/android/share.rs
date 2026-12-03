//! Native Android helpers for the local file handoff (src/handoff.rs):
//!
//! - [`share_bytes`]: publish a place/model file through `MediaStore.Downloads`
//!   (the same grantable `content://` mechanism the crash exporter uses) and
//!   open the system share sheet (`ACTION_SEND` chooser) so it can be sent to
//!   any app — Files, Discord, email, Quick Share, a PC-sync folder, …
//! - [`lan_ipv4`]: the device's current IPv4 address on the local network, for
//!   the "Send to PC" QR (a tiny LAN HTTP server serves the file).
//!
//! No `FileProvider` / androidx resource is needed: a `MediaStore.Downloads`
//! `content://` URI is grantable with `FLAG_GRANT_READ_URI_PERMISSION`, and
//! `androidx.core` is not required for the share path.

/// Share `bytes` as `file_name` (with `mime`) through the Android share sheet.
/// On non-Android targets this is a no-op stub (the desktop UI writes a file
/// through the normal save dialog instead).
#[cfg(target_os = "android")]
pub fn share_bytes(file_name: &str, mime: &str, bytes: &[u8]) -> super::jni::Result<()> {
    use jni::objects::JObject;
    use jni::objects::JValue;
    use jni::{jni_sig, jni_str};

    super::jni::with_activity(|env, activity| {
        let resolver = env
            .call_method(activity, jni_str!("getContentResolver"), jni_sig!("()Landroid/content/ContentResolver;"), &[])?
            .l()?;
        let downloads_uri = env
            .get_static_field(jni_str!("android/provider/MediaStore$Downloads"), jni_str!("EXTERNAL_CONTENT_URI"), jni_sig!("Landroid/net/Uri;"))?
            .l()?;

        // Insert a pending Downloads row.
        let cv = env.new_object(jni_str!("android/content/ContentValues"), jni_sig!("()V"), &[])?;
        let put_str = |env: &mut jni::Env, k: &str, v: &str| -> jni::errors::Result<()> {
            let jk = env.new_string(k)?;
            let jv = env.new_string(v)?;
            env.call_method(&cv, jni_str!("put"), jni_sig!("(Ljava/lang/String;Ljava/lang/String;)V"), &[JValue::Object(&jk), JValue::Object(&jv)])?;
            Ok(())
        };
        put_str(env, "_display_name", file_name)?;
        put_str(env, "mime_type", mime)?;
        put_str(env, "relative_path", "Download/RForge/")?;
        {
            let jk = env.new_string("is_pending")?;
            let jone = env.call_static_method(jni_str!("java/lang/Integer"), jni_str!("valueOf"), jni_sig!("(I)Ljava/lang/Integer;"), &[JValue::Int(1)])?.l()?;
            env.call_method(&cv, jni_str!("put"), jni_sig!("(Ljava/lang/String;Ljava/lang/Integer;)V"), &[JValue::Object(&jk), JValue::Object(&jone)])?;
        }
        let inserted = env
            .call_method(&resolver, jni_str!("insert"), jni_sig!("(Landroid/net/Uri;Landroid/content/ContentValues;)Landroid/net/Uri;"), &[JValue::Object(&downloads_uri), JValue::Object(&cv)])?
            .l()?;
        if inserted.is_null() {
            return Err(jni::errors::Error::NullPtr("MediaStore.Downloads.insert returned null"));
        }

        // Write the bytes.
        let stream = env
            .call_method(&resolver, jni_str!("openOutputStream"), jni_sig!("(Landroid/net/Uri;)Ljava/io/OutputStream;"), &[JValue::Object(&inserted)])?
            .l()?;
        if stream.is_null() {
            return Err(jni::errors::Error::NullPtr("openOutputStream returned null"));
        }
        let write_res: jni::errors::Result<()> = (|| {
            let signed: Vec<i8> = bytes.iter().map(|&b| b as i8).collect();
            let jbytes = env.new_byte_array(signed.len())?;
            jbytes.set_region(env, 0, &signed)?;
            env.call_method(&stream, jni_str!("write"), jni_sig!("([B)V"), &[JValue::Object(&jbytes)])?;
            env.call_method(&stream, jni_str!("flush"), jni_sig!("()V"), &[])?;
            env.call_method(&stream, jni_str!("close"), jni_sig!("()V"), &[])?;
            Ok(())
        })();
        if let Err(err) = write_res {
            let _ = env.call_method(&resolver, jni_str!("delete"), jni_sig!("(Landroid/net/Uri;Ljava/lang/String;[Ljava/lang/String;)I"), &[JValue::Object(&inserted), JValue::Object(&JObject::null()), JValue::Object(&JObject::null())]);
            return Err(err);
        }

        // Clear is_pending so the row is visible / shareable.
        {
            let clear_cv = env.new_object(jni_str!("android/content/ContentValues"), jni_sig!("()V"), &[])?;
            let jk = env.new_string("is_pending")?;
            let jzero = env.call_static_method(jni_str!("java/lang/Integer"), jni_str!("valueOf"), jni_sig!("(I)Ljava/lang/Integer;"), &[JValue::Int(0)])?.l()?;
            env.call_method(&clear_cv, jni_str!("put"), jni_sig!("(Ljava/lang/String;Ljava/lang/Integer;)V"), &[JValue::Object(&jk), JValue::Object(&jzero)])?;
            env.call_method(&resolver, jni_str!("update"), jni_sig!("(Landroid/net/Uri;Landroid/content/ContentValues;Ljava/lang/String;[Ljava/lang/String;)I"), &[JValue::Object(&inserted), JValue::Object(&clear_cv), JValue::Object(&JObject::null()), JValue::Object(&JObject::null())])?;
        }

        // ACTION_SEND with the grantable content URI.
        let action = env.new_string("android.intent.action.SEND")?;
        let intent = env.new_object(jni_str!("android/content/Intent"), jni_sig!("(Ljava/lang/String;)V"), &[JValue::Object(&action)])?;
        let jmime = env.new_string(mime)?;
        env.call_method(&intent, jni_str!("setType"), jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;"), &[JValue::Object(&jmime)])?;
        let extra = env.new_string("android.intent.extra.STREAM")?;
        env.call_method(&intent, jni_str!("putExtra"), jni_sig!("(Ljava/lang/String;Landroid/os/Parcelable;)Landroid/content/Intent;"), &[JValue::Object(&extra), JValue::Object(&inserted)])?;
        // FLAG_GRANT_READ_URI_PERMISSION = 0x00000001
        env.call_method(&intent, jni_str!("addFlags"), jni_sig!("(I)Landroid/content/Intent;"), &[JValue::Int(1)])?;
        let title = env.new_string("Share file")?;
        let chooser = env
            .call_static_method(jni_str!("android/content/Intent"), jni_str!("createChooser"), jni_sig!("(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;"), &[JValue::Object(&intent), JValue::Object(&title)])?
            .l()?;
        env.call_method(activity, jni_str!("startActivity"), jni_sig!("(Landroid/content/Intent;)V"), &[JValue::Object(&chooser)])?;
        Ok(())
    })
}

#[cfg(not(target_os = "android"))]
pub fn share_bytes(_file_name: &str, _mime: &str, _bytes: &[u8]) -> Result<(), String> {
    Err("Sharing through the system share sheet is only available on Android.".to_string())
}

/// The device's current non-loopback IPv4 address (e.g. `192.168.1.42`), read
/// from the active network's `LinkProperties`. `None` when offline / not found.
#[cfg(target_os = "android")]
pub fn lan_ipv4() -> Option<String> {
    use jni::objects::JValue;
    use jni::{jni_sig, jni_str};

    super::jni::with_activity(|env, activity| {
        let svc = env.new_string("connectivity")?;
        let cm = env
            .call_method(activity, jni_str!("getSystemService"), jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"), &[JValue::Object(&svc)])?
            .l()?;
        if cm.is_null() {
            return Ok(None);
        }
        let network = env.call_method(&cm, jni_str!("getActiveNetwork"), jni_sig!("()Landroid/net/Network;"), &[])?.l()?;
        if network.is_null() {
            return Ok(None);
        }
        let lp = env
            .call_method(&cm, jni_str!("getLinkProperties"), jni_sig!("(Landroid/net/Network;)Landroid/net/LinkProperties;"), &[JValue::Object(&network)])?
            .l()?;
        if lp.is_null() {
            return Ok(None);
        }
        let addrs = env.call_method(&lp, jni_str!("getLinkAddresses"), jni_sig!("()Ljava/util/List;"), &[])?.l()?;
        let n = env.call_method(&addrs, jni_str!("size"), jni_sig!("()I"), &[])?.i()?;
        for i in 0..n {
            let la = env.call_method(&addrs, jni_str!("get"), jni_sig!("(I)Ljava/lang/Object;"), &[JValue::Int(i)])?.l()?;
            if la.is_null() {
                continue;
            }
            let inet = env.call_method(&la, jni_str!("getAddress"), jni_sig!("()Ljava/net/InetAddress;"), &[])?.l()?;
            if inet.is_null() {
                continue;
            }
            let host = env.call_method(&inet, jni_str!("getHostAddress"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
            if host.is_null() {
                continue;
            }
            let host = env.as_cast::<jni::objects::JString>(&host)?;
            let s = (*host).to_string();
            // IPv4, not loopback, not link-local.
            if s.contains('.') && !s.starts_with("127.") && !s.starts_with("169.254.") {
                return Ok(Some(s));
            }
        }
        Ok(None)
    })
    .ok()
    .flatten()
}

#[cfg(not(target_os = "android"))]
pub fn lan_ipv4() -> Option<String> {
    None
}
