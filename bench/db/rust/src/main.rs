// Direct query benchmark for bench/db/run.sh. No HTTP. Each worker keeps
// its own connection for the whole run.

use std::env;
use std::process::ExitCode;
use std::time::{Duration, Instant};

fn next(state: i32) -> i32 {
    (state as i64 * 48271 % 2_147_483_647) as i32
}

fn usage() -> ExitCode {
    eprintln!("usage: db-rust <postgres|sqlite> <single|queries20> <seconds> <workers>");
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let (Some(engine), Some(test), Some(seconds), Some(workers)) =
        (args.next(), args.next(), args.next(), args.next())
    else {
        return usage();
    };
    let seconds: u64 = match seconds.parse() {
        Ok(n) if n > 0 => n,
        _ => return usage(),
    };
    let workers: usize = match workers.parse() {
        Ok(n) if n > 0 => n,
        _ => return usage(),
    };
    let per: i64 = if test == "queries20" { 20 } else { 1 };
    let total = match engine.as_str() {
        "postgres" => postgres(per, seconds, workers),
        "sqlite" => sqlite(per, seconds, workers),
        _ => return usage(),
    };
    match total {
        Ok(n) => {
            println!("{n}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("db: {err}");
            ExitCode::from(1)
        }
    }
}

fn postgres(per: i64, seconds: u64, workers: usize) -> Result<i64, String> {
    let url = env::var("DATABASE_URL").map_err(|_| "DATABASE_URL is not set".to_string())?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(workers)
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    runtime.block_on(async move {
        let mut tasks = Vec::with_capacity(workers);
        for w in 1..=workers {
            let url = url.clone();
            tasks.push(tokio::spawn(async move {
                worker_postgres(&url, per, seconds, (w * 997 + 1) as i32).await
            }));
        }
        let mut total = 0;
        for task in tasks {
            total += task.await.map_err(|e| e.to_string())??;
        }
        Ok(total)
    })
}

async fn worker_postgres(url: &str, per: i64, seconds: u64, mut state: i32) -> Result<i64, String> {
    let (client, connection) = tokio_postgres::connect(url, tokio_postgres::NoTls)
        .await
        .map_err(|e| e.to_string())?;
    tokio::spawn(async move {
        let _ = connection.await;
    });
    let statement = client
        .prepare("SELECT id, randomnumber FROM world WHERE id = $1")
        .await
        .map_err(|e| e.to_string())?;
    let query = |state: i32| {
        let statement = statement.clone();
        let client = &client;
        async move {
            let id = 1 + state % 10_000;
            let row = client
                .query_one(&statement, &[&id])
                .await
                .map_err(|e| e.to_string())?;
            let _: i32 = row.get(0);
            let _: i32 = row.get(1);
            Ok::<(), String>(())
        }
    };
    for _ in 0..20 {
        for _ in 0..per {
            state = next(state);
            query(state).await?;
        }
    }
    let start = Instant::now();
    let limit = Duration::from_secs(seconds);
    let mut n = 0;
    while start.elapsed() < limit {
        for _ in 0..per {
            state = next(state);
            query(state).await?;
        }
        n += per;
    }
    Ok(n)
}

fn sqlite(per: i64, seconds: u64, workers: usize) -> Result<i64, String> {
    let path = env::var("SQLITE_PATH").map_err(|_| "SQLITE_PATH is not set".to_string())?;
    let mut threads = Vec::with_capacity(workers);
    for w in 1..=workers {
        let path = path.clone();
        threads.push(std::thread::spawn(move || {
            worker_sqlite(&path, per, seconds, (w * 997 + 1) as i32)
        }));
    }
    let mut total = 0;
    for thread in threads {
        total += thread
            .join()
            .map_err(|_| "a sqlite worker panicked".to_string())??;
    }
    Ok(total)
}

fn worker_sqlite(path: &str, per: i64, seconds: u64, mut state: i32) -> Result<i64, String> {
    let conn = rusqlite::Connection::open(path).map_err(|e| e.to_string())?;
    conn.busy_timeout(Duration::from_secs(5))
        .map_err(|e| e.to_string())?;
    let mut statement = conn
        .prepare("SELECT id, randomnumber FROM world WHERE id = ?")
        .map_err(|e| e.to_string())?;
    let mut once = |state: i32| -> Result<(), String> {
        let id = 1 + state % 10_000;
        let mut rows = statement.query([id]).map_err(|e| e.to_string())?;
        let row = rows
            .next()
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("no world {id}"))?;
        let _: i32 = row.get(0).map_err(|e| e.to_string())?;
        let _: i32 = row.get(1).map_err(|e| e.to_string())?;
        Ok(())
    };
    for _ in 0..20 {
        for _ in 0..per {
            state = next(state);
            once(state)?;
        }
    }
    let start = Instant::now();
    let limit = Duration::from_secs(seconds);
    let mut n = 0;
    while start.elapsed() < limit {
        for _ in 0..per {
            state = next(state);
            once(state)?;
        }
        n += per;
    }
    Ok(n)
}
