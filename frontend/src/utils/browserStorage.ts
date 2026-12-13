/** Preferences are optional in privacy-restricted browsers and embedded views. */
function optionalStorage(kind: 'localStorage' | 'sessionStorage') {
  return {
    getItem(key: string) {
      try { return window[kind].getItem(key); }
      catch { return null; }
    },
    setItem(key: string, value: string) {
      try { window[kind].setItem(key, value); }
      catch { /* Continue with the in-memory preference. */ }
    },
    removeItem(key: string) {
      try { window[kind].removeItem(key); }
      catch { /* The browser may have disabled storage. */ }
    },
  };
}

export const preferences = optionalStorage('localStorage');
export const tabStorage = optionalStorage('sessionStorage');
