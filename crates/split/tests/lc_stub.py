"""Loads langchain_text_splitters' base.py and character.py without langchain-core:
`Document` / `BaseDocumentTransformer` (unused by split_text) are stubbed and the package
__init__ (which imports the HTML / NLP splitters) is skipped."""
import os, sys, types, importlib

def load(site):
    core = types.ModuleType("langchain_core")
    core.__path__ = []
    docs = types.ModuleType("langchain_core.documents")

    class Document:
        def __init__(self, page_content, metadata=None):
            self.page_content, self.metadata = page_content, metadata or {}

    class BaseDocumentTransformer:
        pass

    docs.Document, docs.BaseDocumentTransformer = Document, BaseDocumentTransformer
    sys.modules["langchain_core"], sys.modules["langchain_core.documents"] = core, docs
    pkg = types.ModuleType("langchain_text_splitters")
    pkg.__path__ = [os.path.join(site, "langchain_text_splitters")]
    sys.modules["langchain_text_splitters"] = pkg
    return importlib.import_module("langchain_text_splitters.base"), importlib.import_module("langchain_text_splitters.character")
