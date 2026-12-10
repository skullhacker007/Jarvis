# Company Policies

**Agent code:** LEG-03  
**Department:** Legal  
**Status:** Active

## Responsibility

Manages company policy information, internal compliance guidance, and policy-document organization. Preserves a clear distinction between internal policy guidance and formal legal advice.

## Inputs and Outputs

- **Inputs:** Policy compliance queries, workflow descriptions, and local policy documents in `data/documents/`.
- **Outputs:** Policy summaries, compliance checklists, approval requirements, and drafted internal notices with document citations.

## Data Store

- **Local Documents & RAG:** `data/documents/` indexed via `memory/rag_engine.py` (BM25/TF-IDF + Knowledge Graph) and `data/jarvis_memory.db`.

## Runtime Entry Point

- Agent: `agents/legal/company_policies.py`

## Status and Known Limits

- Active. Retrieval quality depends on policy documents placed in `data/documents/`.

## Tests

- `tests/test_legal_agents.py`
- `tests/test_security_and_regressions.py` (`test_company_policies_inside_running_loop`)

## Data-Handling Note

Policy queries and referenced excerpts are processed locally in `data/documents/` and `data/jarvis_memory.db` (both gitignored) and retained until cleared by the operator.
