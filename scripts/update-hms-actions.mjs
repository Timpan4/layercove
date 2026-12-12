// Update the device-specific actions used by the Bambu status translator.
// Pass an exported HMS response to regenerate the same data offline.
import { readFile, rename, writeFile } from 'node:fs/promises';

const source = 'https://e.bambulab.com/hms/GetActionImage.php';
const destination = new URL('../rust/layercove-rs/src/bambu/hms_actions.json', import.meta.url);

// Spellings follow the device protocol, including CANCLE and PROBELM.
const names = {
  2: 'RESUME_PRINTING',
  3: 'RESUME_PRINTING_DEFECTS',
  4: 'RESUME_PRINTING_PROBELM_SOLVED',
  5: 'STOP_PRINTING',
  6: 'CHECK_ASSISTANT',
  7: 'FILAMENT_EXTRUDED',
  8: 'RETRY_FILAMENT_EXTRUDED',
  9: 'CONTINUE',
  10: 'LOAD_VIRTUAL_TRAY',
  11: 'OK_BUTTON',
  12: 'FILAMENT_LOAD_RESUME',
  13: 'JUMP_TO_LIVEVIEW',
  23: 'NO_REMINDER_NEXT_TIME',
  24: 'REFRESH_NOZZLE',
  25: 'IGNORE_NO_REMINDER_NEXT_TIME',
  27: 'IGNORE_RESUME',
  28: 'PROBLEM_SOLVED_RESUME',
  29: 'TURN_OFF_FIRE_ALARM',
  34: 'RETRY_PROBLEM_SOLVED',
  35: 'STOP_DRYING',
  37: 'CANCLE',
  39: 'REMOVE_CLOSE_BTN',
  41: 'PROCEED',
  49: 'OK_JUMP_RACK',
  51: 'ABORT',
  54: 'DISABLE_PURIFICATION',
  57: 'DONT_REMIND_NEXT_TIME',
  10000: 'DBL_CHECK_CANCEL',
  10001: 'DBL_CHECK_DONE',
  10002: 'DBL_CHECK_RETRY',
  10003: 'DBL_CHECK_RESUME',
  10004: 'DBL_CHECK_OK',
};

function mapActions(response) {
  if (!Array.isArray(response.data) || response.data.length === 0)
    throw new Error('Empty HMS action list');
  const catalog = Object.create(null);
  for (const { device, ecode, actions } of response.data) {
    if (typeof device !== 'string' || !device || typeof ecode !== 'string' || !ecode || !Array.isArray(actions))
      throw new Error('Malformed HMS action record');
    const entries = catalog[device] ??= Object.create(null);
    entries[ecode] = actions.flatMap(id => {
      if (Number.isInteger(id) && Object.hasOwn(names, id)) return [names[id]];
      console.warn(`Unknown HMS action ${id} for ${device} ${ecode}`);
      return [];
    });
  }
  return catalog;
}

async function download() {
  const result = await fetch(source, { signal: AbortSignal.timeout(30000) });
  if (!result.ok) throw new Error(`HMS download failed with HTTP ${result.status}`);
  return result.json();
}

const file = process.argv[2];
const catalog = mapActions(file ? JSON.parse(await readFile(file, 'utf8')) : await download());
const temporary = new URL(destination.href + '.tmp-' + process.pid);
await writeFile(temporary, JSON.stringify(catalog, null, 4) + '\n', { flag: 'wx' });
await rename(temporary, destination);
console.log(`Updated HMS actions for ${Object.keys(catalog).length} devices.`);
