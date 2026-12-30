use super::{metadata, Serialize, Value};

#[derive(Serialize)]
pub struct Window {
    group: String,
    period: String,
    remaining: f64,
    reset: Option<String>,
}

fn rows(provider: &str, v: &Value) -> Vec<Window> {
    let mut out = Vec::new();
    let mut add = |group: &str, period: &str, remaining: Option<f64>, reset: Option<String>| {
        if let Some(n) = remaining.filter(|n| (0.0..=100.0).contains(n)) {
            out.push(Window {
                group: group.chars().take(64).collect(),
                period: period.to_owned(),
                remaining: n,
                reset,
            });
        }
    };
    match provider {
        "codex" => {
            let result = &v["result"];
            let mut bucket = |id: &str, b: &Value| {
                let group = b["limitName"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(id);
                for field in ["primary", "secondary"] {
                    let w = &b[field];
                    let label = match w["windowDurationMins"].as_u64() {
                        Some(10080) => "Haftalık".into(),
                        Some(n) if n % 1440 == 0 => format!("{} gün", n / 1440),
                        Some(n) if n % 60 == 0 => format!("{} saat", n / 60),
                        Some(n) => format!("{n} dk"),
                        None => if field == "primary" {
                            "Birincil"
                        } else {
                            "İkincil"
                        }
                        .into(),
                    };
                    add(
                        if group.eq_ignore_ascii_case("codex") {
                            ""
                        } else {
                            group
                        },
                        &label,
                        w["usedPercent"].as_f64().map(|u| 100. - u),
                        w["resetsAt"].as_i64().map(|s| s.to_string()),
                    );
                }
            };
            if let Some(map) = result["rateLimitsByLimitId"]
                .as_object()
                .filter(|m| !m.is_empty())
            {
                for (id, b) in map {
                    bucket(id, b)
                }
            } else {
                bucket("", &result["rateLimits"])
            }
        }
        "agy" => {
            for g in v["command"]["data"]["groups"]
                .as_array()
                .into_iter()
                .flatten()
            {
                for b in g["buckets"].as_array().into_iter().flatten() {
                    let label = match b["window"].as_str() {
                        Some("weekly") => "Haftalık",
                        Some("5h") => "5 saat",
                        Some("daily") => "Günlük",
                        _ => b["name"].as_str().unwrap_or("Kota"),
                    };
                    add(
                        g["name"].as_str().unwrap_or(""),
                        label,
                        b["remaining_fraction"].as_f64().map(|r| 100. * r),
                        b["reset_time"].as_str().map(str::to_owned),
                    );
                }
            }
        }
        "claude" => {
            let data = &v["response"]["response"];
            if data["rate_limits_available"] == true {
                for (key, group, period) in [
                    ("five_hour", "", "5 saat"),
                    ("seven_day", "", "Haftalık"),
                    ("seven_day_opus", "Opus", "Haftalık"),
                    ("seven_day_sonnet", "Sonnet", "Haftalık"),
                    ("seven_day_oauth_apps", "OAuth", "Haftalık"),
                ] {
                    let b = &data["rate_limits"][key];
                    add(
                        group,
                        period,
                        b["utilization"].as_f64().map(|u| 100. - u),
                        b["resets_at"].as_str().map(str::to_owned),
                    );
                }
            }
        }
        _ => {}
    }
    out
}

#[tauri::command]
pub async fn usage(provider: String) -> Vec<Window> {
    tauri::async_runtime::spawn_blocking(move || {
        metadata(&provider, true)
            .map(|v| rows(&provider, &v))
            .unwrap_or_default()
    })
    .await
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn quotas() {
        let c = rows(
            "codex",
            &json!({"result":{"rateLimitsByLimitId":{"codex":{"primary":{"windowDurationMins":300,"usedPercent":22,"resetsAt":123},"secondary":{"usedPercent":100}}}}}),
        );
        assert_eq!(c[0].remaining, 78.);
        assert_eq!(c[0].reset.as_deref(), Some("123"));
        assert_eq!(c[1].remaining, 0.);
        let g = rows(
            "agy",
            &json!({"command":{"data":{"groups":[{"name":"Gemini","buckets":[{"window":"weekly","remaining_fraction":0.75},{"remaining_fraction":1.3}]}]}}}),
        );
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].remaining, 75.);
        let a = rows(
            "claude",
            &json!({"response":{"response":{"rate_limits_available":true,"rate_limits":{"five_hour":{"utilization":1},"seven_day":null}}}}),
        );
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].remaining, 99.);
        for p in ["claude", "codex", "agy"] {
            assert!(rows(p, &json!({})).is_empty())
        }
    }
    #[test]
    #[ignore = "queries installed providers without a model turn"]
    fn local_quotas() {
        for p in ["codex", "agy"] {
            let v = metadata(p, true).expect(p);
            let list = rows(p, &v);
            println!("{p}: {} windows", list.len());
            assert!(!list.is_empty(), "{p}");
            assert!(list.iter().any(|w| w.reset.is_some()));
        }
    }
}
