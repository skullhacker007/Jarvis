import datetime
import os
import platform

class TemporalContext:
    """
    Dynamically injects real-time temporal and system metrics
    into NAVI's prompt so it always knows the exact date, time, and system state
    using the host's live local timezone.
    """

    @staticmethod
    def get_context_block() -> str:
        now_local = datetime.datetime.now().astimezone()
        local_time_str = now_local.strftime("%Y-%m-%d %I:%M:%S %p")
        day_of_week = now_local.strftime("%A")
        tz_name = now_local.tzname() or "Local"
        raw_offset = now_local.strftime("%z") or "+0000"
        utc_offset = f"UTC{raw_offset[:3]}:{raw_offset[3:]}" if len(raw_offset) == 5 else raw_offset

        # Live hardware metrics (Processor, RAM, Admin status)
        metrics = ""
        try:
            import psutil
            cpu_usage = psutil.cpu_percent(interval=None)
            cores = psutil.cpu_count(logical=False) or 0
            threads = psutil.cpu_count(logical=True) or 0
            ram = psutil.virtual_memory()
            ram_total_gb = ram.total / (1024 ** 3)
            ram_used_gb = ram.used / (1024 ** 3)
            ram_avail_gb = ram.available / (1024 ** 3)
            metrics = (
                f"- Processor: {platform.processor() or 'Unknown'} ({cores} cores / {threads} threads) | CPU Usage: {cpu_usage}%\n"
                f"- RAM: {ram_used_gb:.1f} GB / {ram_total_gb:.1f} GB ({ram_avail_gb:.1f} GB free, {ram.percent}% used)\n"
            )
        except ImportError:
            metrics = f"- Processor: {platform.processor() or 'Unknown'}\n- System Metrics: Available via psutil\n"
        except Exception:
            metrics = ""

        admin_status = "Standard"
        if platform.system() == "Windows":
            try:
                import ctypes
                admin_status = "Full Windows Administrator (Elevated)" if ctypes.windll.shell32.IsUserAnAdmin() else "Standard User"
            except Exception:
                pass

        project_root = os.getcwd()
        skills_list = []
        try:
            from pathlib import Path
            skills_dir = Path(project_root) / "skills"
            if skills_dir.exists():
                skills_list = [p.stem for p in sorted(skills_dir.glob("*.json"))]
        except Exception:
            pass
        skills_line = f"- Custom Skills: {', '.join(skills_list)}\n" if skills_list else ""

        location_env = os.getenv("JARVIS_LOCATION", "").strip()
        location_line = f"- Location: {location_env}\n" if location_env else ""

        return (
            f"[SYSTEM TEMPORAL, ADMIN & HARDWARE CONTEXT]\n"
            f"{location_line}"
            f"- Privileges: {admin_status}\n"
            f"- Project Root: {project_root}\n"
            f"- Timezone: {utc_offset} ({tz_name})\n"
            f"- Current Date: {now_local.strftime('%B %d, %Y')}\n"
            f"- Current Day: {day_of_week}\n"
            f"- Current Local Time: {local_time_str}\n"
            f"- Host OS: {platform.system()} {platform.release()} ({platform.machine()})\n"
            f"{metrics}"
            f"{skills_line}"
            f"--------------------------------------------------"
        )

class ContextCompressor:
    """
    Intelligent context management & conversational summarization:
    When chat history grows beyond budget, extracts high-value factual points
    from older turns into an active conversational memory summary instead
    of abruptly dropping conversational continuity.
    """

    @staticmethod
    def compress_history(history: list, max_turns: int = 10) -> list:
        if not history or len(history) <= max_turns:
            return history or []

        # Retain recent active turns (most recent max_turns - 2)
        retain_count = max(2, max_turns - 2)
        older_turns = history[:-retain_count]
        recent_turns = history[-retain_count:]

        summary_points = []
        for turn in older_turns:
            role = str(turn.get("role", "user")).upper()
            content = str(turn.get("content", "")).strip()
            if content:
                snippet = content[:90] + ("..." if len(content) > 90 else "")
                summary_points.append(f"{role}: {snippet}")

        compressed_node = {
            "role": "system",
            "content": f"[COMPRESSED HISTORICAL CONTEXT]: " + " | ".join(summary_points)
        }
        return [compressed_node] + recent_turns
