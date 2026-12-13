use super::*;
use jiff::{Timestamp, Zoned, civil::DateTime, tz::TimeZone};
fn local(v: &V) -> String {
    v.as_i64()
        .and_then(|n| Timestamp::from_millisecond(n).ok())
        .or_else(|| v.as_str()?.parse::<Timestamp>().ok())
        .map(|t| {
            t.to_zoned(TimeZone::system())
                .strftime("%Y-%m-%dT%H:%M")
                .to_string()
        })
        .unwrap_or_default()
}
fn draft(s: &V, id: &str) -> V {
    let trigger = &s["trigger"];
    let cron = trigger["expression"].as_str().unwrap_or("0 9 * * 1-5");
    let fields = cron.split_whitespace().collect::<Vec<_>>();
    let mut time = "09:00".to_owned();
    let mut day = "1";
    let mode = if trigger["kind"] == "once" {
        "once"
    } else if let [min, hour, "*", "*", d] = fields.as_slice()
        && let Ok(m) = min.parse::<u8>()
    {
        if *hour == "*" && *d == "*" {
            time = format!("00:{m:02}");
            "hourly"
        } else if let Ok(h) = hour.parse::<u8>() {
            time = format!("{h:02}:{m:02}");
            match *d {
                "*" => "daily",
                "1-5" => "weekdays",
                n if n.parse::<u8>().is_ok_and(|v| v < 7) => {
                    day = n;
                    "weekly"
                }
                _ => "custom",
            }
        } else {
            "custom"
        }
    } else {
        "custom"
    };
    let at = if mode == "once" {
        local(&trigger["at"])
    } else {
        (Zoned::now() + Duration::from_secs(3600))
            .strftime("%Y-%m-%dT%H:%M")
            .to_string()
    };
    json!({"name":text(s,"name"),"prompt":text(s,"prompt"),"taskId":s["taskId"].as_str().unwrap_or(id),"mode":mode,"at":at,"time":time,"weekday":day,"cron":cron,"timezone":trigger["timezone"].as_str().unwrap_or(TimeZone::system().iana_name().unwrap_or("UTC")),"missedPolicy":s["missedPolicy"].as_str().unwrap_or("run_once")})
}
fn trigger(t: &V) -> Result<V> {
    if t["mode"] == "once" {
        let date: DateTime = text(t, "at").parse()?;
        return Ok(
            json!({"kind":"once","at":date.to_zoned(TimeZone::system())?.timestamp().to_string()}),
        );
    }
    let (h, m) = text(t, "time").split_once(':').unwrap_or(("0", "0"));
    let m = m.parse::<u8>()?;
    let h = h.parse::<u8>()?;
    let expr = match text(t, "mode") {
        "hourly" => format!("{m} * * * *"),
        "daily" => format!("{m} {h} * * *"),
        "weekdays" => format!("{m} {h} * * 1-5"),
        "weekly" => format!("{m} {h} * * {}", text(t, "weekday")),
        _ => text(t, "cron").to_owned(),
    };
    Ok(json!({"kind":"cron","expression":expr,"timezone":t["timezone"]}))
}
pub async fn request(q: &V) -> Result<V> {
    let id = text(q, "id");
    let t = &q["target"];
    let op = text(q, "op");
    match op {
        "schedule-create" | "schedule-edit" => {
            let mut patch = json!({"name":t["name"],"prompt":t["prompt"],"trigger":trigger(t)?,"missedPolicy":t["missedPolicy"]});
            if op == "schedule-create" {
                patch["taskId"] = json!(id);
                call("schedule.create", json!({"schedule":patch})).await?;
            } else {
                call("schedule.update", json!({"id":t["id"],"patch":patch})).await?;
            }
        }
        "schedule-state" => {
            call(
                "schedule.update",
                json!({"id":t,"patch":{"status":if q["enabled"]==true{"active"}else{"paused"}}}),
            )
            .await?;
        }
        "schedule-remove" | "schedule-run" => {
            call(&op.replace('-', "."), json!({"id":t})).await?;
        }
        _ => {}
    }
    let mut list = call("schedule.list", json!({})).await?;
    if let Some(a) = list.as_array_mut() {
        a.sort_by_key(|v| v["nextRunAt"].as_u64().unwrap_or(u64::MAX));
        for s in a {
            let d = draft(s, id);
            s["next"] = json!(local(&s["nextRunAt"]).replace('T', " "));
            s["summary"] = json!(match text(&d, "mode") {
                "once" => text(&d, "at").replace('T', " "),
                "custom" => text(&d, "cron").to_string(),
                x => format!("{} · {}", x, text(&d, "time")),
            });
            s["draft"] = d;
        }
    }
    Ok(json!({"draft":draft(&V::Null,id),"schedules":list}))
}
pub async fn overview(q: &V) -> Result<V> {
    let mut v = call(
        "assistant.overview",
        json!({"limit":25,"runsOffset":q["runsOffset"],"memoriesOffset":q["memoriesOffset"]}),
    )
    .await?;
    for (key, field) in [("runs", "updatedAt"), ("schedules", "nextRunAt")] {
        for s in v[key].as_array_mut().into_iter().flatten() {
            if s["status"] != "paused" && s["lastStatus"] != "failed" {
                let time = local(&s[field]).replace('T', " ");
                s["timeEn"] = json!(time);
                s["timeZh"] = json!(time)
            }
        }
    }
    Ok(v)
}
