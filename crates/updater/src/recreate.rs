//! A container's settings, from `docker inspect`, made into what creates the
//! same container again from another image.
//!
//! Docker merges an image's defaults (its environment, command, labels, …)
//! into each container's settings. Copied unchanged, the new container would
//! keep the old image's defaults for good, so values that came from the old
//! image are left out and the new image's apply.

use serde_json::{Map, Value, json};

/// How to create the container again.
#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    /// Its name, without Docker's leading `/`.
    pub name: String,
    /// For `POST /containers/create`, with the first network.
    pub body: Value,
    /// Networks to connect after creating it, with their settings.
    pub more_networks: Vec<(String, Value)>,
}

/// `container` and `old_image` are inspected; `image` is the reference the new
/// container runs, such as `ghcr.io/mediacabinet/mediacabinet:latest`.
pub fn spec(container: &Value, old_image: &Value, image: &str) -> Spec {
    let id = container["Id"].as_str().unwrap_or_default();
    let short_id = &id[..id.len().min(12)];
    let name = container["Name"]
        .as_str()
        .unwrap_or_default()
        .trim_start_matches('/')
        .to_string();
    let defaults = &old_image["Config"];

    let mut config = container["Config"].as_object().cloned().unwrap_or_default();
    config.insert("Image".into(), json!(image));
    // Docker names a container's host after its id unless told otherwise.
    if config.get("Hostname").and_then(Value::as_str) == Some(short_id) {
        config.remove("Hostname");
    }
    if let Some(env) = config.get("Env").and_then(Value::as_array) {
        let image_env = defaults["Env"].as_array().cloned().unwrap_or_default();
        let kept: Vec<Value> = env
            .iter()
            .filter(|e| !image_env.contains(e))
            .cloned()
            .collect();
        config.insert("Env".into(), json!(kept));
    }
    for key in [
        "Cmd",
        "Entrypoint",
        "WorkingDir",
        "User",
        "Healthcheck",
        "StopSignal",
        "Shell",
    ] {
        if config.get(key).is_some() && config.get(key) == defaults.get(key) {
            config.remove(key);
        }
    }
    for key in ["Labels", "ExposedPorts", "Volumes"] {
        let image_keys = defaults[key].as_object().cloned().unwrap_or_default();
        if let Some(Value::Object(map)) = config.get_mut(key) {
            map.retain(|k, v| {
                // Labels the image set to the same value; ports and volumes it declared.
                image_keys
                    .get(k)
                    .is_none_or(|image| key == "Labels" && image != v)
            });
        }
    }

    let mut body = Value::Object(config);
    body["HostConfig"] = container["HostConfig"].clone();
    keep_volumes(&mut body["HostConfig"], &container["Mounts"]);

    let mode = container["HostConfig"]["NetworkMode"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let networks = container["NetworkSettings"]["Networks"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let shares_another = mode == "host" || mode == "none" || mode.starts_with("container:");
    let mut more_networks = vec![];
    if !shares_another && !networks.is_empty() {
        // The network it was started on first, as only one can be given when creating.
        let first = if networks.contains_key(&mode) {
            mode.clone()
        } else {
            networks.keys().next().cloned().unwrap_or_default()
        };
        let mut endpoints = Map::new();
        for (network, endpoint) in &networks {
            let endpoint = endpoint_settings(endpoint, short_id);
            if *network == first {
                endpoints.insert(network.clone(), endpoint);
            } else {
                more_networks.push((network.clone(), endpoint));
            }
        }
        body["NetworkingConfig"] = json!({ "EndpointsConfig": endpoints });
    }
    Spec {
        name,
        body,
        more_networks,
    }
}

/// Adds the volumes Docker made by itself for folders the image declares, such as
/// `/data` when nothing was mounted there. They're only in the container's
/// `mounts`, and without them the new container would start with empty ones.
fn keep_volumes(host: &mut Value, mounts: &Value) {
    let mut binds = host["Binds"].as_array().cloned().unwrap_or_default();
    let given = host["Mounts"].as_array().cloned().unwrap_or_default();
    let before = binds.len();
    for mount in mounts.as_array().into_iter().flatten() {
        let (Some(name), Some(to)) = (mount["Name"].as_str(), mount["Destination"].as_str()) else {
            continue;
        };
        let known = given.iter().any(|m| m["Target"] == to)
            || binds
                .iter()
                .filter_map(Value::as_str)
                .any(|b| b.split(':').nth(1) == Some(to));
        if mount["Type"] == "volume" && !known {
            let mode = if mount["RW"] == false {
                ":ro"
            } else {
                ""
            };
            binds.push(json!(format!("{name}:{to}{mode}")));
        }
    }
    if binds.len() > before {
        host["Binds"] = json!(binds);
    }
}

/// What was set for a container on a network, without what Docker assigned
/// when it joined (its address, ids, the alias of its old id).
fn endpoint_settings(endpoint: &Value, short_id: &str) -> Value {
    let mut out = Map::new();
    for key in ["IPAMConfig", "Links", "DriverOpts"] {
        if let Some(value) = endpoint.get(key).filter(|v| !v.is_null()) {
            out.insert(key.into(), value.clone());
        }
    }
    if let Some(aliases) = endpoint["Aliases"].as_array() {
        let aliases: Vec<&Value> = aliases
            .iter()
            .filter(|a| a.as_str() != Some(short_id))
            .collect();
        if !aliases.is_empty() {
            out.insert("Aliases".into(), json!(aliases));
        }
    }
    Value::Object(out)
}

/// A container's image reference split into the image and its tag, such as
/// `ghcr.io/mediacabinet/mediacabinet` and `latest`. A digest reference has no tag.
pub fn split_reference(reference: &str) -> (String, Option<String>) {
    if reference.contains('@') {
        let image = reference.split('@').next().unwrap_or_default();
        return (image.to_string(), None);
    }
    // A colon after the last slash starts the tag; before it, it's a port.
    let last_slash = reference.rfind('/').map(|i| i + 1).unwrap_or(0);
    match reference[last_slash..].find(':') {
        Some(at) => {
            let at = last_slash + at;
            (
                reference[..at].to_string(),
                Some(reference[at + 1..].to_string()),
            )
        }
        None => (reference.to_string(), Some("latest".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn container() -> Value {
        json!({
            "Id": "0123456789abcdef0123",
            "Name": "/mediacabinet",
            "Config": {
                "Hostname": "0123456789ab",
                "Image": "ghcr.io/mediacabinet/mediacabinet:latest",
                "Env": ["TZ=Europe/Berlin", "CABINET_DATA_DIR=/data", "PATH=/usr/bin"],
                "Cmd": null,
                "Entrypoint": ["media-cabinet"],
                "Labels": {
                    "org.opencontainers.image.version": "2026.1.0",
                    "com.docker.compose.service": "mediacabinet",
                    "tv.mediacabinet.updater.target": "true"
                },
                "ExposedPorts": { "8420/tcp": {}, "9000/tcp": {} },
                "Volumes": { "/data": {} }
            },
            "HostConfig": { "NetworkMode": "cabinet_default", "Binds": ["/srv/data:/data"] },
            "NetworkSettings": { "Networks": {
                "cabinet_default": {
                    "Aliases": ["mediacabinet", "0123456789ab"],
                    "IPAddress": "172.18.0.2", "NetworkID": "n1", "EndpointID": "e1"
                },
                "proxy": { "Aliases": null, "IPAMConfig": { "IPv4Address": "10.0.0.5" } }
            }}
        })
    }

    fn image() -> Value {
        json!({ "Config": {
            "Env": ["CABINET_DATA_DIR=/data", "PATH=/usr/bin"],
            "Entrypoint": ["media-cabinet"],
            "Labels": { "org.opencontainers.image.version": "2026.1.0" },
            "ExposedPorts": { "8420/tcp": {} },
            "Volumes": { "/data": {} }
        }})
    }

    #[test]
    fn keeps_what_was_set_and_drops_the_old_images_defaults() {
        let s = spec(
            &container(),
            &image(),
            "ghcr.io/mediacabinet/mediacabinet:latest",
        );
        assert_eq!(s.name, "mediacabinet");
        let b = &s.body;
        assert_eq!(b["Image"], "ghcr.io/mediacabinet/mediacabinet:latest");
        assert!(b.get("Hostname").is_none());
        assert_eq!(b["Env"], json!(["TZ=Europe/Berlin"]));
        assert!(b.get("Entrypoint").is_none());
        assert_eq!(
            b["Labels"],
            json!({
                "com.docker.compose.service": "mediacabinet",
                "tv.mediacabinet.updater.target": "true"
            })
        );
        assert_eq!(b["ExposedPorts"], json!({ "9000/tcp": {} }));
        assert_eq!(b["Volumes"], json!({}));
        assert_eq!(b["HostConfig"]["Binds"], json!(["/srv/data:/data"]));
        assert_eq!(
            b["NetworkingConfig"]["EndpointsConfig"],
            json!({ "cabinet_default": { "Aliases": ["mediacabinet"] } })
        );
        assert_eq!(
            s.more_networks,
            vec![(
                "proxy".to_string(),
                json!({ "IPAMConfig": { "IPv4Address": "10.0.0.5" } })
            )]
        );
    }

    #[test]
    fn a_volume_docker_made_goes_along() {
        let mut c = container();
        c["Mounts"] = json!([
            { "Type": "bind", "Source": "/srv/data", "Destination": "/data", "RW": true },
            { "Type": "volume", "Name": "3f9a", "Destination": "/config", "RW": true },
            { "Type": "volume", "Name": "socket", "Destination": "/run/updater", "RW": true },
        ]);
        c["HostConfig"]["Mounts"] =
            json!([{ "Type": "volume", "Source": "socket", "Target": "/run/updater" }]);
        let binds = |c: &Value| spec(c, &image(), "x:latest").body["HostConfig"]["Binds"].clone();
        assert_eq!(binds(&c), json!(["/srv/data:/data", "3f9a:/config"]));

        // `docker run` without `-v`: the server's data is only in that volume.
        c["HostConfig"]["Binds"] = Value::Null;
        c["Mounts"] = json!([{ "Type": "volume", "Name": "77c1", "Destination": "/data" }]);
        assert_eq!(binds(&c), json!(["77c1:/data"]));
    }

    #[test]
    fn host_networking_needs_no_endpoints() {
        let mut c = container();
        c["HostConfig"]["NetworkMode"] = json!("host");
        let s = spec(&c, &image(), "x:latest");
        assert!(s.body.get("NetworkingConfig").is_none());
        assert!(s.more_networks.is_empty());
    }

    #[test]
    fn splits_references() {
        let split = |r: &str| split_reference(r);
        assert_eq!(
            split("ghcr.io/mediacabinet/mediacabinet:2026.2"),
            (
                "ghcr.io/mediacabinet/mediacabinet".into(),
                Some("2026.2".into())
            )
        );
        assert_eq!(
            split("ghcr.io/mediacabinet/mediacabinet"),
            (
                "ghcr.io/mediacabinet/mediacabinet".into(),
                Some("latest".into())
            )
        );
        assert_eq!(
            split("localhost:5000/cabinet:dev"),
            ("localhost:5000/cabinet".into(), Some("dev".into()))
        );
        assert_eq!(split("cabinet@sha256:ab"), ("cabinet".into(), None));
    }
}
