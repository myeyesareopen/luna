use super::launcher::{self, Launch};
use super::Role;
use crate::store::{clip, s};
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value as V};
use std::{path::Path, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    process::{ChildStdin, ChildStdout},
    time::timeout,
};

pub(super) struct Transport {
    pub launch: Launch,
    stdin: ChildStdin,
    stdout: Lines<BufReader<ChildStdout>>,
    seq: u64,
}

fn redact(mut line: String, gateway_key: &str) -> String {
    let search = std::env::var("DEEPSEEK_API_KEY").unwrap_or_default();
    for key in [gateway_key, &search] {
        if !key.is_empty() {
            line = line.replace(key, "[已隐藏]");
        }
    }
    line
}

pub(super) fn response(frame: V) -> Result<V> {
    if let Some(err) = frame.get("error") {
        bail!("DSH 调用失败，{}", clip(s(&err["message"]), 450));
    }
    ensure!(frame.get("result").is_some(), "DSH 返回的响应缺少结果");
    Ok(frame["result"].clone())
}

impl Transport {
    pub fn spawn(role: Role, dir: Option<&Path>) -> Result<Self> {
        Self::from_launch(launcher::launch(role, dir)?)
    }
    pub(super) fn from_launch(mut launch: Launch) -> Result<Self> {
        let stdin = launch.child.stdin.take().context("缺少 DSH 标准输入")?;
        let stdout =
            BufReader::new(launch.child.stdout.take().context("缺少 DSH 标准输出")?).lines();
        Ok(Self {
            launch,
            stdin,
            stdout,
            seq: 0,
        })
    }
    pub async fn send(&mut self, mut frame: V) -> Result<()> {
        frame["jsonrpc"] = json!("2.0");
        let mut raw = serde_json::to_vec(&frame)?;
        raw.push(b'\n');
        self.stdin.write_all(&raw).await.context("DSH 连接中断")?;
        self.stdin.flush().await?;
        Ok(())
    }
    pub async fn read(&mut self) -> Result<V> {
        let l = self
            .stdout
            .next_line()
            .await?
            .context("DSH 连接中断，请检查版本和配置")?;
        let frame: V = serde_json::from_str(&redact(l, &self.launch.gateway_key))
            .context("DSH 输出不是有效的 ACP 消息")?;
        ensure!(frame["jsonrpc"] == "2.0", "不支持的 DSH 协议");
        Ok(frame)
    }
    pub async fn request(&mut self, method: &str, params: V) -> Result<u64> {
        self.seq += 1;
        self.send(json!({"id":self.seq,"method":method,"params":params}))
            .await?;
        Ok(self.seq)
    }
    pub async fn reject(&mut self, f: &V) -> Result<()> {
        if f["method"] == "session/request_permission" {
            self.send(json!({"id":f["id"],"result":{"outcome":{"outcome":"cancelled"}}}))
                .await
        } else {
            self.send(json!({"id":f["id"],"error":{"code":-32601,"message":"Unsupported by Luna"}}))
                .await
        }
    }
    pub async fn call(&mut self, method: &str, params: V) -> Result<V> {
        let key = self.request(method, params).await?;
        timeout(Duration::from_secs(60), async {
            loop {
                let v = self.read().await?;
                if v["method"].is_null() && v["id"] == key {
                    return response(v);
                }
                if !v["id"].is_null() && !v["method"].is_null() {
                    self.reject(&v).await?
                }
            }
        })
        .await
        .with_context(|| format!("DSH {method} 响应超时"))?
    }
    pub async fn shutdown(mut self) {
        let _ = self.stdin.shutdown().await;
        drop(self.stdin);
        let _ = timeout(Duration::from_secs(8), self.launch.child.wait()).await;
    }
}
