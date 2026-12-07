// ============================================================================
// JARVIS CPU-Only Webcam PC Control Engine
// One-Euro Filter + Palm-Normalized Features + Clutch/Hysteresis State Machine
// ============================================================================

class OneEuroFilter1D {
  constructor(minCutoff = 1.2, beta = 0.04, dCutoff = 1.0) {
    this.minCutoff = minCutoff;
    this.beta = beta;
    this.dCutoff = dCutoff;
    this.xPrev = null;
    this.dxPrev = 0;
    this.tPrev = null;
  }

  reset() {
    this.xPrev = null;
    this.dxPrev = 0;
    this.tPrev = null;
  }

  _alpha(cutoff, dt) {
    const tau = 1.0 / (2.0 * Math.PI * cutoff);
    return 1.0 / (1.0 + tau / dt);
  }

  filter(x, tMs) {
    if (this.xPrev === null || this.tPrev === null) {
      this.xPrev = x;
      this.dxPrev = 0;
      this.tPrev = tMs;
      return x;
    }
    const dt = Math.max(0.001, (tMs - this.tPrev) / 1000.0);
    this.tPrev = tMs;

    const dx = (x - this.xPrev) / dt;
    const aD = this._alpha(this.dCutoff, dt);
    const dxHat = aD * dx + (1 - aD) * this.dxPrev;
    this.dxPrev = dxHat;

    const cutoff = this.minCutoff + this.beta * Math.abs(dxHat);
    const a = this._alpha(cutoff, dt);
    const xHat = a * x + (1 - a) * this.xPrev;
    this.xPrev = xHat;
    return xHat;
  }
}

export class GestureControlEngine {
  constructor({ invokeFn, onStatusChange } = {}) {
    this.invokeFn = invokeFn || null;
    this.onStatusChange = onStatusChange || null;

    this.enabled = false;
    this.paused = false;
    this.sensitivity = 1900; // Base pixels per normalized frame width
    this.scrollSensitivity = 2600;
    this.snapEnabled = true;

    this.filterX = new OneEuroFilter1D(1.3, 0.05, 1.0);
    this.filterY = new OneEuroFilter1D(1.3, 0.05, 1.0);

    // State machine
    this.state = "IDLE"; // IDLE | MOVE | SCROLL | PINCH_LEFT | DRAG | PAUSED
    this.prevTrackX = null;
    this.prevTrackY = null;
    this.prevScrollY = null;

    // Pinch hysteresis & click/drag timers
    this.leftPinchActive = false;
    this.leftPinchStartMs = 0;
    this.dragActive = false;
    this.lastLeftClickMs = 0;

    this.rightPinchActive = false;
    this.lastRightClickMs = 0;

    // Hover UIA snap tracking
    this.lastMoveMs = 0;
    this.lastSnapMs = 0;
    this.snappedThisHover = false;

    // Dynamic swipe sliding window (open palm)
    this.palmHistory = [];
    this.lastSwipeMs = 0;

    // Open-palm safety pause hold
    this.openPalmStartMs = 0;
    this.palmToggleLock = false;

    // Async invoke gate so IPC never queues up
    this.moveInFlight = false;
    this.pendingDx = 0;
    this.pendingDy = 0;
    this.lastActionLabel = "READY";
  }

  setInvoke(fn) {
    this.invokeFn = fn;
  }

  setEnabled(flag) {
    this.enabled = Boolean(flag);
    this.paused = false;
    this.resetTracking();
    if (!this.enabled && this.dragActive) {
      this._sendPointer("left_up");
      this.dragActive = false;
    }
    this._emitStatus(this.enabled ? "ARMED (POINT TO MOVE)" : "OFF");
  }

  togglePause() {
    if (!this.enabled) return false;
    this.paused = !this.paused;
    this.resetTracking();
    if (this.paused && this.dragActive) {
      this._sendPointer("left_up");
      this.dragActive = false;
    }
    this._emitStatus(this.paused ? "PAUSED (PALM HOLD / HOTKEY)" : "ACTIVE");
    return this.paused;
  }

  resetTracking() {
    this.filterX.reset();
    this.filterY.reset();
    this.prevTrackX = null;
    this.prevTrackY = null;
    this.prevScrollY = null;
    this.leftPinchActive = false;
    this.rightPinchActive = false;
    this.palmHistory = [];
    this.openPalmStartMs = 0;
  }

  _emitStatus(label) {
    this.lastActionLabel = label;
    if (typeof this.onStatusChange === "function") {
      this.onStatusChange({
        enabled: this.enabled,
        paused: this.paused,
        state: this.paused ? "PAUSED" : this.state,
        label
      });
    }
  }

  async _sendPointer(action, dx = 0, dy = 0) {
    if (!this.invokeFn) return;
    try {
      await this.invokeFn("gesture_pointer_event", { action, dx, dy });
    } catch (_) {
      // Ignore transient IPC errors
    }
  }

  async _sendHotkeys(keys) {
    if (!this.invokeFn) return;
    try {
      await this.invokeFn("desktop_press_keys", { keys });
    } catch (_) {}
  }

  _queueRelativeMove(dx, dy) {
    this.pendingDx += dx;
    this.pendingDy += dy;
    if (this.moveInFlight || !this.invokeFn) return;

    const sendDx = Math.round(this.pendingDx);
    const sendDy = Math.round(this.pendingDy);
    if (sendDx === 0 && sendDy === 0) return;

    this.pendingDx -= sendDx;
    this.pendingDy -= sendDy;
    this.moveInFlight = true;

    this.invokeFn("gesture_pointer_event", { action: "move_rel", dx: sendDx, dy: sendDy })
      .catch(() => {})
      .finally(() => {
        this.moveInFlight = false;
        if (Math.abs(this.pendingDx) >= 1 || Math.abs(this.pendingDy) >= 1) {
          this._queueRelativeMove(0, 0);
        }
      });
  }

  static _dist(a, b) {
    return Math.hypot(a.x - b.x, a.y - b.y);
  }

  /**
   * Extract scale-invariant hand pose features from 21 MediaPipe hand landmarks.
   */
  extractFeatures(lm) {
    if (!lm || lm.length < 21) return null;
    const wrist = lm[0];
    const middleMcp = lm[9];
    const palmScale = Math.max(0.025, GestureControlEngine._dist(wrist, middleMcp));

    const isExtended = (tipIdx, pipIdx) =>
      GestureControlEngine._dist(wrist, lm[tipIdx]) >
      GestureControlEngine._dist(wrist, lm[pipIdx]) * 1.12;

    const indexUp = isExtended(8, 6);
    const middleUp = isExtended(12, 10);
    const ringUp = isExtended(16, 14);
    const pinkyUp = isExtended(20, 18);

    const thumbIndexRatio = GestureControlEngine._dist(lm[4], lm[8]) / palmScale;
    const thumbMiddleRatio = GestureControlEngine._dist(lm[4], lm[12]) / palmScale;

    return {
      palmScale,
      indexUp,
      middleUp,
      ringUp,
      pinkyUp,
      openPalm: indexUp && middleUp && ringUp && pinkyUp,
      thumbIndexRatio,
      thumbMiddleRatio,
      // Index MCP (lm[5]) stays stable even when pinching thumb+index!
      anchorX: lm[5].x,
      anchorY: lm[5].y,
      palmCenterX: lm[9].x,
      palmCenterY: lm[9].y
    };
  }

  /**
   * Process one frame of hand landmarks (pass primary hand landmarks array of 21 pts).
   */
  processLandmarks(landmarks, nowMs = performance.now(), isMirrored = false) {
    if (!this.enabled) return null;

    if (!landmarks || landmarks.length < 21) {
      if (this.dragActive) {
        this._sendPointer("left_up");
        this.dragActive = false;
      }
      this.resetTracking();
      this.state = "IDLE";
      return { state: this.paused ? "PAUSED" : "IDLE", label: this.paused ? "PAUSED" : "NO HAND" };
    }

    const f = this.extractFeatures(landmarks);
    if (!f) return null;

    // X direction: facing webcam, moving right in real world decreases raw x unless mirrored
    const mirrorSign = isMirrored ? 1 : -1;

    // 1. Open-palm safety kill-switch (hold 1.0s to pause/resume) + dynamic swipes
    if (f.openPalm && f.thumbIndexRatio > 0.55) {
      if (this.openPalmStartMs === 0) {
        this.openPalmStartMs = nowMs;
      } else if (!this.palmToggleLock && nowMs - this.openPalmStartMs > 1000) {
        this.palmToggleLock = true;
        this.togglePause();
      }

      if (!this.paused) {
        this.palmHistory.push({ x: f.palmCenterX, y: f.palmCenterY, t: nowMs });
        if (this.palmHistory.length > 15) this.palmHistory.shift();

        if (this.palmHistory.length >= 6 && nowMs - this.lastSwipeMs > 700) {
          const first = this.palmHistory[0];
          const last = this.palmHistory[this.palmHistory.length - 1];
          const dt = Math.max(16, last.t - first.t);
          if (dt < 450) {
            const dxTotal = (last.x - first.x) * mirrorSign;
            const dyTotal = last.y - first.y;
            if (Math.abs(dxTotal) > 0.22 && Math.abs(dxTotal) > Math.abs(dyTotal) * 1.6) {
              this.lastSwipeMs = nowMs;
              this.palmHistory = [];
              this.openPalmStartMs = 0;
              if (dxTotal > 0) {
                this._sendHotkeys("Alt+Tab");
                this._emitStatus("SWIPE RIGHT → ALT+TAB");
              } else {
                this._sendHotkeys("Alt+Left");
                this._emitStatus("SWIPE LEFT → BACK");
              }
            } else if (dyTotal < -0.22 && Math.abs(dyTotal) > Math.abs(dxTotal) * 1.6) {
              this.lastSwipeMs = nowMs;
              this.palmHistory = [];
              this.openPalmStartMs = 0;
              this._sendHotkeys("Win+Tab");
              this._emitStatus("SWIPE UP → TASK VIEW");
            }
          }
        }
      }
      this.prevTrackX = null;
      this.prevTrackY = null;
      this.prevScrollY = null;
      if (!this.paused) this.state = "IDLE";
      return { state: this.paused ? "PAUSED" : "IDLE", label: this.lastActionLabel };
    } else {
      this.openPalmStartMs = 0;
      this.palmToggleLock = false;
      this.palmHistory = [];
    }

    if (this.paused) {
      return { state: "PAUSED", label: "PAUSED (HOLD PALM 1S)" };
    }

    // 2. Right-Click (Thumb + Middle pinch)
    if (!this.rightPinchActive && f.thumbMiddleRatio < 0.34 && !f.leftPinchActive) {
      this.rightPinchActive = true;
      if (nowMs - this.lastRightClickMs > 450) {
        this.lastRightClickMs = nowMs;
        this._sendPointer("right_click");
        this._emitStatus("RIGHT CLICK");
      }
    } else if (this.rightPinchActive && f.thumbMiddleRatio > 0.48) {
      this.rightPinchActive = false;
    }

    // 3. Left-Click / Double-Click / Drag (Thumb + Index pinch with hysteresis)
    if (!this.leftPinchActive && f.thumbIndexRatio < 0.34) {
      this.leftPinchActive = true;
      this.leftPinchStartMs = nowMs;
      this.dragActive = false;
      this.state = "PINCH_LEFT";
      this._emitStatus("PINCH");
    } else if (this.leftPinchActive && !this.dragActive && nowMs - this.leftPinchStartMs > 260) {
      this.dragActive = true;
      this.state = "DRAG";
      this._sendPointer("left_down");
      this._emitStatus("DRAGGING");
    } else if (this.leftPinchActive && f.thumbIndexRatio > 0.48) {
      this.leftPinchActive = false;
      if (this.dragActive) {
        this.dragActive = false;
        this._sendPointer("left_up");
        this._emitStatus("DROP");
      } else {
        if (nowMs - this.lastLeftClickMs < 380) {
          this.lastLeftClickMs = 0;
          this._sendPointer("double_click");
          this._emitStatus("DOUBLE CLICK");
        } else {
          this.lastLeftClickMs = nowMs;
          this._sendPointer("left_click");
          this._emitStatus("CLICK");
        }
      }
    }

    // 4. Two-Finger Scroll Mode (Index + Middle up, Ring + Pinky down)
    if (!this.leftPinchActive && f.indexUp && f.middleUp && !f.ringUp && !f.pinkyUp) {
      this.state = "SCROLL";
      const sy = this.filterY.filter(f.anchorY, nowMs);
      if (this.prevScrollY !== null) {
        const dy = sy - this.prevScrollY;
        if (Math.abs(dy) > 0.0025) {
          const wheelDelta = Math.round(-dy * this.scrollSensitivity);
          if (wheelDelta !== 0) {
            this._sendPointer("scroll", 0, wheelDelta);
            this._emitStatus(wheelDelta > 0 ? "SCROLL UP" : "SCROLL DOWN");
          }
        }
      }
      this.prevScrollY = sy;
      this.prevTrackX = null;
      this.prevTrackY = null;
      return { state: "SCROLL", label: this.lastActionLabel };
    }
    this.prevScrollY = null;

    // 5. Relative Cursor Move (Clutch: Index extended OR active Drag)
    const clutchEngaged = (f.indexUp && !f.middleUp && !f.ringUp && !f.pinkyUp) || this.dragActive || this.leftPinchActive;
    if (clutchEngaged) {
      if (!this.dragActive && !this.leftPinchActive) {
        this.state = "MOVE";
      }
      const fx = this.filterX.filter(f.anchorX, nowMs);
      const fy = this.filterY.filter(f.anchorY, nowMs);

      if (this.prevTrackX !== null && this.prevTrackY !== null) {
        const dxNorm = (fx - this.prevTrackX) * mirrorSign;
        const dyNorm = fy - this.prevTrackY;
        const speed = Math.hypot(dxNorm, dyNorm);

        if (speed > 0.0012) {
          const gain = this.sensitivity * (1.0 + Math.min(2.8, speed * 42.0));
          this._queueRelativeMove(dxNorm * gain, dyNorm * gain);
          this.lastMoveMs = nowMs;
          this.snappedThisHover = false;
        } else if (
          this.snapEnabled &&
          !this.dragActive &&
          !this.snappedThisHover &&
          this.lastMoveMs > 0 &&
          nowMs - this.lastMoveMs > 140 &&
          nowMs - this.lastSnapMs > 450 &&
          this.invokeFn
        ) {
          this.snappedThisHover = true;
          this.lastSnapMs = nowMs;
          this.invokeFn("gesture_snap_cursor", { radius: 26 })
            .then((res) => {
              if (res && res.snapped && res.label) {
                this._emitStatus(`SNAP: ${res.label.slice(0, 18)}`);
              }
            })
            .catch(() => {});
        }
      }
      this.prevTrackX = fx;
      this.prevTrackY = fy;
    } else {
      this.prevTrackX = null;
      this.prevTrackY = null;
      if (!this.leftPinchActive) {
        this.state = "IDLE";
      }
    }

    return { state: this.state, label: this.lastActionLabel };
  }
}
