use super::*;
pub mod outcome;
use jiff::{Timestamp, tz::TimeZone};

fn field(expr: &str, min: u8, max: u8) -> Result<u64> {
    let mut mask = 0;
    for part in expr.split(',') {
        let (span, step) = part.split_once('/').unwrap_or((part, "1"));
        let n = step.parse::<usize>()?;
        ensure!(n > 0, "Invalid cron step");
        let (lo, hi) = if span == "*" {
            (min, max)
        } else if let Some((a, b)) = span.split_once('-') {
            (a.parse()?, b.parse()?)
        } else {
            let val = span.parse()?;
            (val, if part.contains('/') { max } else { val })
        };
        ensure!(lo >= min && hi <= max && lo <= hi, "Invalid cron range");
        for i in (lo..=hi).step_by(n) {
            mask |= 1u64 << i
        }
    }
    Ok(mask)
}
fn next(trigger: &V, now: u64) -> Result<u64> {
    if trigger["kind"] == "once" {
        let at = text(trigger, "at").parse::<Timestamp>()?.as_millisecond();
        ensure!(at > now as i64, "Choose a future time");
        return Ok(at as u64);
    }
    ensure!(trigger["kind"] == "cron", "Invalid trigger");
    let tz = TimeZone::get(text(trigger, "timezone"))?;
    let p = text(trigger, "expression")
        .split_whitespace()
        .collect::<Vec<_>>();
    ensure!(p.len() == 5, "Expected five cron fields");
    let masks = [
        field(p[0], 0, 59)?,
        field(p[1], 0, 23)?,
        field(p[2], 1, 31)?,
        field(p[3], 1, 12)?,
        field(p[4], 0, 7)?,
    ];
    for minute in now / 60000 + 1..=now / 60000 + 5 * 366 * 1440 {
        let date = Timestamp::from_millisecond((minute * 60000) as i64)?.to_zoned(tz.clone());
        let dow = date.weekday().to_sunday_zero_offset();
        let day = masks[2] & (1 << date.day()) != 0;
        let week = masks[4] & (1 << dow) != 0 || dow == 0 && masks[4] & 128 != 0;
        let matches = if p[2] == "*" || p[4] == "*" {
            day && week
        } else {
            day || week
        };
        if matches
            && masks[0] & (1 << date.minute()) != 0
            && masks[1] & (1 << date.hour()) != 0
            && masks[3] & (1 << date.month()) != 0
        {
            return Ok(minute * 60000);
        }
    }
    bail!("No upcoming occurrence")
}
fn commit(s: &mut State, v: V) -> Result<()> {
    save(home().join("schedules.json"), &v)?;
    s.schedules = v;
    Ok(())
}
pub fn edit(s: &mut State, m: &str, i: &V) -> Result<V> {
    let mut v = s.schedules.clone();
    let rows = v["schedules"].as_array_mut().context("Invalid schedules")?;
    let creating = m == "schedule.create";
    let idx = if creating {
        let task = text(&i["schedule"], "taskId");
        s.meta(task)?;
        rows.push(json!({"id":uid(),"taskId":task,"status":"active","createdAt":now(),"missedPolicy":"run_once"}));
        rows.len() - 1
    } else {
        rows.iter()
            .position(|r| r["id"] == i["id"])
            .context("Unknown schedule")?
    };
    if m == "schedule.remove" {
        rows.remove(idx);
        commit(s, v)?;
        return Ok(json!(true));
    }
    let row = &mut rows[idx];
    let patch = if creating {
        &i["schedule"]
    } else {
        &i["patch"]
    };
    if let Some(required) = patch.get("requireOutcome") {
        ensure!(required.is_boolean() && s.meta(text(row,"taskId"))?["purpose"]=="assistant", "Outcome reporting requires an assistant schedule");
        row["requireOutcome"] = required.clone();
    }
    for k in ["name", "prompt", "trigger", "missedPolicy", "status"] {
        if !patch[k].is_null() {
            row[k] = patch[k].clone()
        }
    }
    ensure!(
        !text(row, "prompt").trim().is_empty() && !text(row, "name").trim().is_empty(),
        "Enter name and prompt"
    );
    row["updatedAt"] = json!(now());
    row["nextRunAt"] = if row["status"] == "active" {
        json!(next(&row["trigger"], now())?)
    } else {
        V::Null
    };
    let out = row.clone();
    commit(s, v)?;
    Ok(out)
}
fn target(parent: &V, row: &V) -> V {
    if parent["purpose"] != "assistant" {
        return parent.clone();
    }
    let at = now();
    json!({"id":uid(),"title":row["name"],"workspace":parent["workspace"],
        "purpose":"background","parentTaskId":parent["id"],"scheduleId":row["id"],"requireOutcome":row["requireOutcome"],
        "providerId":parent["providerId"],"model":parent["model"],"capabilities":parent["capabilities"],
        "trusted":parent["trusted"],"createdAt":at,"updatedAt":at,"hasMessages":false})
}

pub fn publish(s: &mut State, child: &V, args: &V) -> Result<String> {
    let parent = text(child, "parentTaskId");
    ensure!(
        child["purpose"] == "background"
            && child["scheduleId"].is_string()
            && s.meta(parent)?["purpose"] == "assistant",
        "Missing assistant schedule"
    );
    if child["requireOutcome"] != true {
        return enqueue(s,child,text(child,"scheduleId"),args);
    }
    let id = text(child,"id");
    let run = &s.active.get(id).context("Inactive schedule")?.run;
    outcome::validate(s.events.get(id).map(Vec::as_slice).unwrap_or_default(),run,args)?;
    let mut report = args.clone();
    let zh = s.config["language"] == "zh-CN";
    let label = match text(args,"outcome") {
        "changed" => if zh {"已执行"} else {"Changed"},
        "partial" => if zh {"部分完成"} else {"Partially completed"},
        "no_change" => if zh {"无符合条件的项目"} else {"Nothing eligible"},
        _ => if zh {"受阻"} else {"Blocked"},
    };
    report["text"] = json!(format!("**{label}** · {}",text(args,"text")));
    let mut result: V = serde_json::from_str(&enqueue(s,child,text(child,"scheduleId"),&report)?)?;
    ensure!(result["queued"]==true,"Duplicate report key. Use a unique key for this occurrence.");
    result["outcome"]=args["outcome"].clone();
    Ok(result.to_string())
}
pub(super) fn enqueue(s:&mut State, child:&V, scope:&str, args:&V)->Result<String>{
    let parent=text(child,"parentTaskId");
    let key = text(args, "key").trim();
    let body = text(args, "text").trim();
    ensure!(
        (1..=300).contains(&key.chars().count()) && (1..=12000).contains(&body.chars().count()),
        "Invalid report"
    );
    let source = format!("{parent}:{scope}:{key}");
    let hash = ring::digest::digest(&ring::digest::SHA256, source.as_bytes());
    let id = format!(
        "update-{}",
        hash.as_ref()[..12]
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect::<String>()
    );
    if delivered(s, parent, &id) || s.schedules["pendingReports"][&id].is_object() {
        return Ok(json!({"queued":false,"duplicate":true}).to_string());
    }
    let mut v = s.schedules.clone();
    let heading = if s.config["language"] == "zh-CN" {
        "子任务结果"
    } else {
        "Task result"
    };
    let title = text(child, "title");
    let stamp = jiff::Zoned::now().strftime("%m-%d %H:%M").to_string();
    v["pendingReports"][&id] = json!({"type":"report","runId":id,"parent":parent,
        "text":format!("**{heading} · {title}** · {stamp}\n\n{body}"),
        "backgroundUpdate":{"taskId":child["id"],"title":title,"text":body}});
    commit(s, v)?;
    Ok(json!({"queued":true,"duplicate":false}).to_string())
}
fn delivered(s: &State, parent: &str, id: &str) -> bool {
    s.events
        .get(parent)
        .into_iter()
        .flatten()
        .any(|e| e["payload"]["runId"] == id)
        || s.histories
            .get(parent)
            .into_iter()
            .flatten()
            .any(|t| t["id"] == id)
}
pub(super) fn flush(s: &mut State) -> Result<()> {
    let Some(pending) = s.schedules["pendingReports"]
        .as_object()
        .filter(|p| !p.is_empty())
        .cloned()
    else {
        return Ok(());
    };
    let mut v = s.schedules.clone();
    for (id, p) in pending {
        let parent = text(&p, "parent");
        if s.active.contains_key(parent) {
            continue;
        }
        if !delivered(s, parent, &id) {
            s.event(parent, p.clone())?;
        }
        v["pendingReports"].as_object_mut().unwrap().remove(&id);
    }
    if v != s.schedules {
        commit(s, v)?
    }
    Ok(())
}

pub async fn launch(db: Shared, id: &str, manual: bool) -> Result<V> {
    let (row, task) = {
        let mut s = db.lock().unwrap();
        let mut v = s.schedules.clone();
        let r = v["schedules"]
            .as_array_mut()
            .and_then(|rs| rs.iter_mut().find(|r| r["id"] == id))
            .context("Unknown schedule")?;
        ensure!(r["monitor"].is_null(), "Monitoring unavailable");
        ensure!(r["lastStatus"] != "running", "Already running");
        let at = now();
        let parent = s.meta(text(r, "taskId"))?;
        if parent["purpose"] != "assistant" && s.active.contains_key(text(r, "taskId")) {
            bail!("Task busy")
        }
        let mut skip = false;
        if !manual {
            let due = r["nextRunAt"].as_u64().context("No next run")?;
            ensure!(r["status"] == "active" && due <= at, "Not due");
            skip = r["missedPolicy"] == "skip" && at - due > 60000;
            if r["trigger"]["kind"] == "once" {
                r["status"] = json!("completed");
                r["nextRunAt"] = V::Null
            } else {
                r["nextRunAt"] = json!(next(&r["trigger"], at)?)
            }
        }
        r["lastRunAt"] = json!(at);
        r["lastStatus"] = json!(if skip { "skipped" } else { "running" });
        let row = r.clone();
        commit(&mut s, v)?;
        if skip {
            return Ok(json!(false));
        }
        let t = target(&parent, &row);
        let task = text(&t, "id").to_owned();
        if t["purpose"] == "background" && t["id"] != parent["id"] {
            s.tasks.insert(task.clone(), t.clone());
            if let Err(err) = s.event(&task, json!({"type":"metadata","task":t})) {
                s.tasks.remove(&task);
                let mut v = s.schedules.clone();
                if let Some(r) = v["schedules"]
                    .as_array_mut()
                    .and_then(|rs| rs.iter_mut().find(|r| r["id"] == id))
                {
                    r["lastStatus"] = json!("failed");
                }
                commit(&mut s, v)?;
                return Err(err);
            }
        }
        (row, task)
    };
    let result = session::submit(db.clone(), &task, json!({"text":row["prompt"]}), false).await;
    let run = result.as_ref().ok().map(|r| text(r, "runId").to_owned());
    let key = id.to_owned();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(250)).await;
            let mut s = db.lock().unwrap();
            if s.active
                .get(&task)
                .is_some_and(|a| Some(&a.run) == run.as_ref())
            {
                continue;
            }
            let ok =
                run.as_deref().is_some_and(|id| {
                    s.events.get(&task).into_iter().flatten().rev().any(|e| {
                        e["payload"]["runId"] == id && e["payload"]["event"]["type"] == "done"
                    })
                });
            let required = row["requireOutcome"] == true;
            let receipt = run.as_deref().and_then(|id| outcome::recorded(s.events.get(&task)?,id));
            let status = outcome::status(ok,required,receipt.as_deref());
            if required && receipt.is_none() && let Ok(child) = s.meta(&task) {
                let message = if s.config["language"]=="zh-CN" {"本次运行未提交可核验的结果，已标记为失败。"} else {"Run failed to submit a verifiable outcome."};
                let _ = enqueue(&mut s,&child,&key,&json!({"key":task,"text":message}));
            }
            let mut v = s.schedules.clone();
            if let Some(r) = v["schedules"].as_array_mut().and_then(|rs| {
                rs.iter_mut()
                    .find(|r| r["id"] == key && r["lastRunAt"] == row["lastRunAt"])
            }) {
                r["lastStatus"] = json!(status);
                let _ = commit(&mut s, v);
            }
            break;
        }
    });
    result
}
pub async fn watch(db: Shared) {
    loop {
        tokio::time::sleep(Duration::from_secs(5)).await;
        let _ = flush(&mut db.lock().unwrap());
        let due: Vec<_> = db.lock().unwrap().schedules["schedules"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| {
                r["status"] == "active" && r["nextRunAt"].as_u64().is_some_and(|n| n <= now())
            })
            .map(|r| text(r, "id").to_owned())
            .collect();
        for id in due {
            let _ = launch(db.clone(), &id, false).await;
        }
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn scheduled_assistant_work_is_private_and_fresh() {
        let p = json!({"id":"a","purpose":"assistant","model":"m","workspace":"/tmp"});
        let r = json!({"id":"s","name":"check"});
        let t = target(&p, &r);
        assert_ne!(t["id"], target(&p, &r)["id"]);
        assert_ne!(t["id"], p["id"]);
        assert_eq!(t["purpose"], "background");
        assert_eq!(t["parentTaskId"], "a");
        assert_eq!(t["scheduleId"], "s");
        assert_eq!(t["model"], "m");
        let ordinary = json!({"id":"o"});
        assert_eq!(target(&ordinary, &r), ordinary);
    }
    use super::*;
    #[test]
    fn reports_wait_for_idle_and_survive_restart_once() -> Result<()> {
        // Run in a child so other tests never see this temporary profile.
        if env::var_os("SHUN_REPORT_FIXTURE").is_none() {
            let dir = env::temp_dir().join(uid());
            fs::create_dir(&dir)?;
            let status = std::process::Command::new(env::current_exe()?)
                .env("SHUN_REPORT_FIXTURE", "1")
                .env("SHUN_HOME", &dir)
                .env("SHUN_USER_DATA", dir.join("desktop"))
                .args([
                    "--exact",
                    "schedules::tests::reports_wait_for_idle_and_survive_restart_once",
                ])
                .status()?;
            fs::remove_dir_all(dir)?;
            assert!(status.success());
            return Ok(());
        }
        let mut s = State::load()?;
        let p = s.create("", true)?;
        let parent = text(&p, "id");
        let row = json!({"id":"s","name":"check"});
        let child = target(&p, &row);
        let a = json!({"key":"day-1","text":"brief"});
        assert!(publish(&mut s, &p, &a).is_err());
        publish(&mut s, &child, &a)?;
        s.active.insert(
            parent.into(),
            Live {
                run: uid(),
                cancel: watch::channel(false).0,
                queue: Default::default(),
            },
        );
        flush(&mut s)?;
        assert_eq!(s.snapshot(parent, None)?["turns"], json!([]));
        let mut s = State::load()?;
        flush(&mut s)?;
        let result: V = serde_json::from_str(&publish(&mut s, &target(&p, &row), &a)?)?;
        assert_eq!(result["duplicate"], true);
        flush(&mut s)?;
        let snapshot = s.snapshot(parent, None)?;
        let turns = snapshot["turns"].as_array().unwrap();
        assert_eq!(turns.len(), 1);
        assert_eq!(turns[0]["role"], "assistant");
        assert_eq!(turns[0]["backgroundUpdate"]["text"], "brief");
        assert!(s.active.is_empty());
        Ok(())
    }
    #[test]
    fn weekdays() -> Result<()> {
        let stamp = |s: &str| s.parse::<Timestamp>().unwrap().as_millisecond() as u64;
        assert_eq!(
            next(
                &json!({"kind":"cron","expression":"0 3 * * 1-5","timezone":"Asia/Shanghai"}),
                stamp("2026-12-11T00:00:00Z")
            )?,
            stamp("2026-12-13T19:00:00Z")
        );
        Ok(())
    }
}
