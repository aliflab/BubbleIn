// Google Drive bridge (see src/drive.rs): sign-in with Google Identity Services, then Drive REST v3.
// Scope drive.file: BubbleIn only sees files it created or opened, never the rest of the Drive.
(() => {
  const SCOPE = "https://www.googleapis.com/auth/drive.file";
  const API = "https://www.googleapis.com";
  let token = null, expires = 0, client = null, clientFor = "", pending = null;

  function getToken(clientId) {
    if (token && clientFor === clientId && Date.now() < expires - 60000) return Promise.resolve(token);
    if (!window.google?.accounts?.oauth2) {
      return Promise.reject(new Error("Google sign-in hasn't loaded (offline or blocked by an extension). Try again in a moment."));
    }
    if (!client || clientFor !== clientId) {
      clientFor = clientId;
      token = null;
      client = google.accounts.oauth2.initTokenClient({
        client_id: clientId,
        scope: SCOPE,
        callback: (r) => {
          const p = pending; pending = null;
          if (!p) return;
          if (r.error) return p.reject(new Error(`Google sign-in failed: ${r.error_description || r.error}`));
          token = r.access_token;
          expires = Date.now() + r.expires_in * 1000;
          p.resolve(token);
        },
        error_callback: (e) => {
          const p = pending; pending = null;
          p?.reject(new Error(e.type === "popup_closed" ? "Google sign-in was closed." :
            e.type === "popup_failed_to_open" ? "The Google sign-in pop-up was blocked. Allow pop-ups for this site." :
            `Google sign-in failed (${e.type}).`));
        },
      });
    }
    return new Promise((resolve, reject) => {
      pending?.reject(new Error("Google sign-in was restarted."));
      pending = { resolve, reject };
      client.requestAccessToken({ prompt: "" });
    });
  }

  async function call(clientId, url, opts = {}) {
    const t = await getToken(clientId);
    let res;
    try {
      res = await fetch(url, { ...opts, headers: { ...(opts.headers || {}), Authorization: `Bearer ${t}` } });
    } catch {
      throw new Error("Could not reach Google Drive. Are you offline?");
    }
    if (res.status === 401) token = null; // expired or revoked: sign in again next time
    if (!res.ok) {
      let msg = res.statusText;
      try { msg = (await res.json()).error.message || msg; } catch {}
      const e = new Error(`Google Drive: ${msg} (${res.status})`);
      e.status = res.status;
      throw e;
    }
    return res;
  }

  function multipart(meta, csv) {
    const b = "bubblein" + Math.random().toString(36).slice(2);
    const body = `--${b}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n${JSON.stringify(meta)}\r\n` +
      `--${b}\r\nContent-Type: text/csv; charset=UTF-8\r\n\r\n${csv}\r\n--${b}--`;
    return { method: "POST", headers: { "Content-Type": `multipart/related; boundary=${b}` }, body };
  }

  window.bubbleinDrive = {
    // Updates fileId (or creates a new file if it's empty or gone); resolves to the file id.
    async save(clientId, fileId, name, csv) {
      if (fileId) {
        try {
          const r = await call(clientId, `${API}/upload/drive/v3/files/${encodeURIComponent(fileId)}?uploadType=multipart&fields=id`,
            { ...multipart({ name }, csv), method: "PATCH" });
          return (await r.json()).id;
        } catch (e) {
          if (e.status !== 404) throw e;
        }
      }
      const r = await call(clientId, `${API}/upload/drive/v3/files?uploadType=multipart&fields=id`,
        multipart({ name, mimeType: "text/csv" }, csv));
      return (await r.json()).id;
    },
    // JSON list of { id, name, modifiedTime }, newest first.
    async list(clientId) {
      const q = encodeURIComponent("mimeType='text/csv' and trashed=false");
      const r = await call(clientId, `${API}/drive/v3/files?q=${q}&orderBy=modifiedTime%20desc&pageSize=50&fields=files(id,name,modifiedTime)`);
      return JSON.stringify((await r.json()).files || []);
    },
    async open(clientId, fileId) {
      const r = await call(clientId, `${API}/drive/v3/files/${encodeURIComponent(fileId)}?alt=media`);
      return await r.text();
    },
  };
})();
