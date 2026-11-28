import fs from 'fs';
import path from 'path';
import { execSync } from 'child_process';
import { fileURLToPath } from 'url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const rootDir = path.resolve(__dirname, '..');
const srcExe = path.join(rootDir, 'src-tauri', 'target', 'release', 'jarvis.exe');
const destExe = path.join(rootDir, 'Jarvis.exe');
const srcDll = path.join(rootDir, 'src-tauri', 'target', 'release', 'WebView2Loader.dll');
const destDll = path.join(rootDir, 'WebView2Loader.dll');

if (!fs.existsSync(srcExe)) {
  console.error(`[build:exe] Error: Executable not found at ${srcExe}`);
  process.exit(1);
}

function copyWithStopAndRetry(src, dest) {
  try {
    fs.copyFileSync(src, dest);
    return;
  } catch (err) {
    if (err.code !== 'EBUSY' && err.code !== 'EPERM') throw err;
  }
  console.log('[build:exe] Jarvis.exe is currently running. Closing running process to replace binary...');
  try {
    execSync('taskkill /f /im Jarvis.exe /im jarvis.exe', { stdio: 'ignore' });
  } catch {}
  for (let attempt = 1; attempt <= 6; attempt++) {
    execSync('powershell -Command "Start-Sleep -Milliseconds 600"');
    try {
      fs.copyFileSync(src, dest);
      return;
    } catch (err) {
      if (attempt === 6) throw err;
    }
  }
}

copyWithStopAndRetry(srcExe, destExe);

if (fs.existsSync(srcDll)) {
  try {
    fs.copyFileSync(srcDll, destDll);
    console.log(`[build:exe] Copied WebView2Loader.dll to ${destDll}`);
  } catch (err) {
    console.warn(`[build:exe] Warning: Could not copy WebView2Loader.dll:`, err.message);
  }
}

console.log(`\n========================================`);
console.log(`  JARVIS Build Complete!`);
console.log(`  Executable created: ${destExe}`);
console.log(`========================================\n`);
