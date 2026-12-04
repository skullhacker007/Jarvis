import asyncio
from core.llm_client import LLMRouter
from memory.rag_engine import HybridRAGEngine
from .base import LegalAgent


class CompanyPoliciesAgent(LegalAgent):
    agent_code = "LEG-03"
    agent_name = "Company Policies"

    def __init__(self, rag_engine=None, llm_router=None):
        self.rag_engine = rag_engine or HybridRAGEngine()
        self.llm_router = llm_router or LLMRouter()

    def execute(self, prompt: str) -> dict:
        clean_prompt = (prompt or "").strip()
        if not clean_prompt:
            return self.blocked(
                "No company-policy question was provided.",
                "empty_request",
            )

        retrieved = self.rag_engine.query(clean_prompt)
        citations = retrieved.get("citations") or []

        async def generate():
            chunks = []
            async for chunk in self.llm_router.stream_reply(
                clean_prompt,
                system_instruction_override=(
                    "You are JARVIS's company policy assistant. "
                    "Use retrieved policy context, identify missing information, "
                    "and clearly distinguish policy guidance from legal advice."
                ),
                task="policy",
                options={"num_predict": 220, "temperature": 0.25},
            ):
                chunks.append(chunk)
            return "".join(chunks)

        try:
            asyncio.get_running_loop()
            from concurrent.futures import ThreadPoolExecutor

            with ThreadPoolExecutor(max_workers=1) as pool:
                response = pool.submit(asyncio.run, generate()).result()
        except RuntimeError:
            response = asyncio.run(generate())
        if not response:
            response = str(retrieved.get("answer") or "")
        return self.success(
            response,
            citations=citations,
            data={"legal_advice_disclaimer": "This is internal policy guidance, not legal advice."},
        )
