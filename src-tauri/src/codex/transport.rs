use super::launcher;
use crate::store::{clip, s};
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value as V};
use std::{collections::VecDeque, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    process::{Child, ChildStdin, ChildStdout},
    time::timeout,
};

pub(super) struct Transport {
    child: Child,
    pending: VecDeque<V>,
    stdin: ChildStdin,
    stdout: Lines<BufReader<ChildStdout>>,
    seq: u64,
    _temp: Option<tempfile::TempDir>,
}

pub(super) fn response(mut frame: V) -> Result<V> {
    if let Some(err) = frame.get("error") {
        bail!("Codex 调用失败，{}", clip(s(&err["message"]), 450));
    }
    ensure!(frame.get("result").is_some(), "Codex 返回的响应缺少结果");
    Ok(frame["result"].take())
}

impl Transport {
    pub fn spawn() -> Result<Self> {
        let (child, temp) = launcher::launch()?;
        let mut wire = Self::from_child(child)?;
        wire._temp = Some(temp);
        Ok(wire)
    }

    pub(super) fn from_child(mut child: Child) -> Result<Self> {
        let stdin = child.stdin.take().context("缺少 Codex 标准输入")?;
        let stdout = BufReader::new(child.stdout.take().context("缺少 Codex 标准输出")?).lines();
        Ok(Self {
            child,
            pending: VecDeque::new(),
            stdin,
            stdout,
            seq: 0,
            _temp: None,
        })
    }
    pub async fn send(&mut self, frame: V) -> Result<()> {
        let mut raw = serde_json::to_vec(&frame)?;
        raw.push(b'\n');
        self.stdin.write_all(&raw).await.context("Codex 连接中断")?;
        self.stdin.flush().await?;
        Ok(())
    }
    pub async fn read(&mut self) -> Result<V> {
        if let Some(frame) = self.pending.pop_front() {
            return Ok(frame);
        }
        self.read_next().await
    }
    async fn read_next(&mut self) -> Result<V> {
        let l = self
            .stdout
            .next_line()
            .await?
            .context("Codex 连接中断，请检查版本和配置")?;
        serde_json::from_str(&l).context("Codex 输出不是有效的 JSON 消息")
    }
    pub async fn request(&mut self, method: &str, params: V) -> Result<u64> {
        self.seq += 1;
        self.send(json!({"id":self.seq,"method":method,"params":params}))
            .await?;
        Ok(self.seq)
    }
    pub async fn reject(&mut self, f: &V) -> Result<()> {
        self.send(json!({"id":f["id"],"error":{"code":-32601,"message":"Unsupported by Luna"}}))
            .await
    }
    pub async fn call(&mut self, method: &str, params: V) -> Result<V> {
        let key = self.request(method, params).await?;
        timeout(Duration::from_secs(60), async {
            loop {
                let v = self.read_next().await?;
                if v["method"].is_null() && v["id"] == key {
                    return response(v).with_context(|| format!("Codex {method} 调用失败"));
                }
                // Streams and authorization requests can race the turn/start response.
                if method == "turn/start" && v["params"]["threadId"].is_string() {
                    self.pending.push_back(v);
                } else if !v["id"].is_null() && !v["method"].is_null() {
                    self.reject(&v).await?
                }
            }
        })
        .await
        .with_context(|| format!("Codex {method} 响应超时"))?
    }
    pub async fn shutdown(mut self) {
        let _ = self.stdin.shutdown().await;
        drop(self.stdin);
        let _ = timeout(Duration::from_secs(8), self.child.wait()).await;
    }
}
