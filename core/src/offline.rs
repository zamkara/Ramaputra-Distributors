//! The page that stands in when the website cannot be reached (no network, the server down): a small local page that tries again
//! by itself and goes to the website when it answers, in place of the web view's own error page. The shell loads it when `reachable`
//! says no; it is only text and a script, and goes to the website's address (`UPSTREAM`) alone.

use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

/// Whether the website's host answers a connection (not whether the page works: only whether there is a way to it).
pub fn reachable() -> bool {
    let Ok(site) = crate::UPSTREAM.parse::<url::Url>() else {
        return true;
    };
    let (Some(host), Some(port)) = (site.host_str(), site.port_or_known_default()) else {
        return true;
    };
    (host, port)
        .to_socket_addrs()
        .ok()
        .and_then(|mut addresses| addresses.next())
        .is_some_and(|address| TcpStream::connect_timeout(&address, Duration::from_secs(3)).is_ok())
}

pub fn html() -> String {
    PAGE.replace("__SITE__", crate::UPSTREAM)
}

const PAGE: &str = r#"<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Distributor</title>
<style>
:root{color-scheme:light dark;--bg:#fff;--fg:#171717;--muted:#6b6b6b;--line:#e2e2e2;--btn:#171717;--btnfg:#fff}
@media (prefers-color-scheme:dark){:root{--bg:#171717;--fg:#ededed;--muted:#a0a0a0;--line:#2e2e2e;--btn:#ededed;--btnfg:#171717}}
html,body{height:100%;margin:0;background:var(--bg);color:var(--fg);font:14px/1.5 system-ui,-apple-system,"Segoe UI",sans-serif}
main{height:100%;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:8px;text-align:center;padding:24px;box-sizing:border-box}
svg{width:40px;height:40px;stroke:var(--muted);fill:none;stroke-width:1.5;stroke-linecap:round;stroke-linejoin:round}
h1{margin:8px 0 0;font-size:16px;font-weight:600}
p{margin:0;max-width:340px;color:var(--muted)}
button{margin-top:12px;padding:6px 14px;border:0;border-radius:6px;background:var(--btn);color:var(--btnfg);font:inherit;font-weight:500;cursor:pointer}
button[disabled]{opacity:.6;cursor:default}
</style></head><body><main>
<svg viewBox="0 0 24 24"><path d="M2 8.8a15 15 0 0 1 20 0M5 12.5a10 10 0 0 1 14 0M8.5 16a5 5 0 0 1 7 0"/><circle cx="12" cy="19.5" r=".6"/><path d="M3 3l18 18"/></svg>
<h1 id="t"></h1><p id="d"></p><button id="b"></button></main>
<script>
const S={en:["No connection","Distributor cannot reach the server. It tries again by itself.","Try again"],id:["Tidak ada koneksi","Distributor tidak dapat menjangkau server. Akan dicoba lagi otomatis.","Coba lagi"]};
const s=S[(navigator.language||"en").slice(0,2)]||S.en;
t.textContent=s[0];d.textContent=s[1];b.textContent=s[2];
const SITE="__SITE__";
let busy=false;
async function check(){if(busy)return;busy=true;b.disabled=true;
 try{await fetch(SITE+"/?"+Date.now(),{mode:"no-cors",cache:"no-store"});location.replace(SITE)}catch(e){}
 busy=false;b.disabled=false}
b.onclick=check;setInterval(check,3000);addEventListener("online",check);
</script></body></html>"#;
