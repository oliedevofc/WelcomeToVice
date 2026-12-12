"""Writes, for each Xbox DLL the title imports but d3d12_xs.dll (the engine's own), its
names header (.gerado.h), its jumps (.asm) and its .def with the exact names.
use: python -I gerar.py <importacoes.json> <output folder>"""
import json, pathlib, sys
imp = json.load(open(sys.argv[1]))
out = pathlib.Path(sys.argv[2]); out.mkdir(parents=True, exist_ok=True)
for dll, nomes in imp.items():
    if dll.lower() == "d3d12_xs.dll":
        continue
    base = dll[:-4]
    q = len(nomes)
    c = [f"#define QTD {q}", "static const char *const NOMES[QTD] = {"] + [f'    "{n}",' for n in nomes] + ["};", "static void chamada(int i, void *de);"]
    c += [f"static __declspec(noinline) void *pronto_{i}(void) {{ chamada({i}, _ReturnAddress()); return 0; }}" for i in range(q)]
    c += ["static void *const PRONTOS[QTD] = {"] + [f"    (void *)pronto_{i}," for i in range(q)] + ["};"]
    (out / f"{base}.gerado.h").write_text("\n".join(c) + "\n", encoding="ascii")
    a = ["_DATA SEGMENT", "PUBLIC nativo_slots", f"nativo_slots QWORD {q} DUP (0)", "_DATA ENDS", "_TEXT SEGMENT"]
    for i in range(q):
        a += [f"t_{i} PROC", f"    jmp QWORD PTR nativo_slots+{8 * i}", f"t_{i} ENDP"]
    a += ["_TEXT ENDS", "END"]
    (out / f"{base}.asm").write_text("\n".join(a) + "\n", encoding="ascii")
    d = [f"LIBRARY {dll}", "EXPORTS", "    nativo_tabela"] + [f"    {n}=t_{i}" for i, n in enumerate(nomes)]
    (out / f"{base}.def").write_text("\n".join(d) + "\n", encoding="ascii")
    print(dll, q)
