use axle_config::Proxy;
use axle_proxy::Route;
use axle_run::Notice;
use axle_task_graph::{Plan, TaskKind};

use crate::output::joined_or;
use crate::run;

fn not_started(message: String, hint: &str) -> Notice {
    Notice {
        code: "proxy-not-started",
        message,
        hint: hint.to_owned(),
    }
}

pub(crate) fn start(proxy: &Proxy, plan: &Plan, json: bool) -> Option<axle_proxy::Proxy> {
    if proxy.routes.is_empty()
        || !plan
            .tasks
            .iter()
            .any(|task| task.kind == TaskKind::LongRunning)
    {
        return None;
    }
    let Some(port) = &proxy.port else {
        run::warn(
            json,
            &not_started(
                "the [proxy] section of axle.toml has routes but no port, so Axle didn't start the proxy".to_owned(),
                "Add a port under [proxy], such as port = 3000.",
            ),
        );
        return None;
    };
    let routes: Vec<Route> = proxy
        .routes
        .iter()
        .map(|(path, upstream)| Route {
            path: path.clone(),
            host: upstream.host.clone(),
            port: upstream.port,
        })
        .collect();
    match axle_proxy::start(port.value, routes) {
        Ok(started) => {
            if !json {
                let sent: Vec<String> = proxy
                    .routes
                    .iter()
                    .rev()
                    .map(|(path, upstream)| format!("{path} to {upstream}"))
                    .collect();
                axle_ui::line(&format!(
                    "The proxy at http://localhost:{} sends {}.\n",
                    port.value,
                    joined_or(&sent, "nothing")
                ));
            }
            Some(started)
        }
        Err(error) => {
            run::warn(
                json,
                &not_started(
                    format!(
                        "Axle couldn't start the proxy on port {}: {error}",
                        port.value
                    ),
                    "Another program may have the port: stop it, or choose another port under [proxy] in axle.toml.",
                ),
            );
            None
        }
    }
}
