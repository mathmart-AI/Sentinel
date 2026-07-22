'''Normalise tous les scripts PowerShell Sentinel pour Windows PowerShell 5.1.'''

from pathlib import Path


UTF8_BOM = b'\xef\xbb\xbf'
ROOT = Path(__file__).resolve().parent


def fix_file(filepath: Path) -> bool:
    content = filepath.read_bytes()

    # Retirer les BOM empilés avant d'en remettre exactement un.
    while content.startswith(UTF8_BOM):
        content = content[len(UTF8_BOM):]

    text = content.decode('utf-8')
    # Normaliser aussi les anciens retours CR isolés.
    text = text.replace('\r\n', '\n').replace('\r', '\n').replace('\n', '\r\n')
    normalized = UTF8_BOM + text.encode('utf-8')
    if filepath.read_bytes() == normalized:
        return False

    filepath.write_bytes(normalized)
    return True


def powershell_files():
    files = [*ROOT.rglob('*.ps1'), *ROOT.rglob('*.psm1')]
    return sorted(
        path for path in files
        if 'node_modules' not in path.parts and path.is_file()
    )


if __name__ == '__main__':
    changed = 0
    files = powershell_files()
    for path in files:
        was_changed = fix_file(path)
        changed += int(was_changed)
        state = 'corrigé' if was_changed else 'déjà conforme'
        print(f'{path.relative_to(ROOT)}: {state}')
    print(f'{len(files)} fichier(s) vérifié(s), {changed} modifié(s)')
