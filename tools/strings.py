"""Собирает все надписи программы и сверяет их с русским переводом.
python tools/strings.py        показать, чего не хватает и что лишнее
python tools/strings.py list   показать все надписи"""
import glob, os, re, sys
sys.stdout.reconfigure(encoding="utf8")
os.chdir(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
S = r'"((?:[^"\\]|\\.)*)"'
PO = "lang/ru/LC_MESSAGES/lullaby-sc.po"

def used():
    out = {}
    for f in sorted(glob.glob("ui/*.slint")):
        s = open(f, encoding="utf8").read()
        for m in re.finditer(r"@tr\(\s*" + S, s): out.setdefault(m[1], f)
    for f in sorted(glob.glob("src/*.rs")):
        s = open(f, encoding="utf8").read().split("#[cfg(test)]\nmod tests")[0]
        # t("..."), tf("..."), а также варианты внутри t(if ..., t(match ... и t([...
        for m in re.finditer(r"(?<![\w.])tf?\(", s):
            depth, i, text = 1, m.end(), False
            while depth and i < len(s):
                c = s[i]
                if text:
                    if c == "\\": i += 1
                    elif c == '"': text = False
                elif c == '"': text = True
                elif c in "([{": depth += 1
                elif c in ")]}": depth -= 1
                i += 1
            body = s[m.end():i - 1]
            if s[m.start():m.end()] == "tf(":
                k = re.match(r"\s*(?:if [^{]*\{\s*)?" + S, body)
                if k: out.setdefault(k[1], f)
                continue
            for k in re.finditer(S, body):
                before = body[:k.start()].rstrip()
                # Строка в сравнении или в чужом вызове надписью не является.
                if before.endswith(("==", "!=")) or re.search(r"[\w!]\($", before): continue
                out.setdefault(k[1], f)
    for f, pat in (("src/helper.rs", r'note: ' + S), ("src/api.rs", None), ("src/backdrop.rs", None), ("src/layout.rs", None), ("src/custom.rs", None)):
        s = open(f, encoding="utf8").read()
        if pat:
            for m in re.finditer(pat, s): out.setdefault(m[1], f)
        for block in re.findall(r"// НАДПИСИ\n(.*?)// КОНЕЦ НАДПИСЕЙ", s, re.S):
            for m in re.finditer(S, block): out.setdefault(m[1], f)
    out.setdefault("Another service", "src/helper.rs")
    for m in re.finditer(r"pub const (?:TRACKS|PLAYLISTS|ALBUMS|PEOPLE): &str = " + S, open("src/api.rs", encoding="utf8").read()): out.setdefault(m[1], "src/api.rs")
    return out

def table():
    s = open(PO, encoding="utf8").read()
    return {a: b for a, b in re.findall(r'^msgid ' + S + r'\nmsgstr ' + S, s, re.M) if a}

if __name__ == "__main__":
    u, p = used(), table()
    if "list" in sys.argv:
        for k, f in u.items(): print(f"{f}\t{k}")
        sys.exit()
    wrong = []
    def bad(*what): wrong.append(what); print(*what)
    for k in u:
        if k not in p: bad("НЕТ ПЕРЕВОДА", u[k], k)
    for k in p:
        if k not in u: bad("ЛИШНЕЕ", k)
    for a, b in p.items():
        if sorted(re.findall(r"\{\d*\}", a)) != sorted(re.findall(r"\{\d*\}", b)): bad("ПОДСТАНОВКИ", a, "|", b)
        if re.search("[—–]", b): bad("ТИРЕ", b)
        if "ё" in b.lower(): bad("Ё", b)
        if "  " in b: bad("ДВА ПРОБЕЛА", b)
        if a[-1:] in ".!?:" and a[-1] != b[-1]: bad("КОНЕЦ", a, "|", b)
        if a[-1:] not in ".!?:" and b[-1:] in ".!?:": bad("КОНЕЦ", a, "|", b)
    print(len(u), "надписей,", len(p), "переведено")
    sys.exit(bool(wrong))
