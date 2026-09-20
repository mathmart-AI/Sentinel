'''Normalise tous les scripts PowerShell Sentinel pour Windows PowerShell 5.1.'''

import os
import sys
from pathlib import Path


UTF8_BOM = b'\xef\xbb\xbf'
ROOT = Path(__file__).resolve().parent


def fix_file(filepath: Path) -> bool:
    original = filepath.read_bytes()
    content = original

    # Retirer les BOM empilés avant d'en remettre exactement un.
    while content.startswith(UTF8_BOM):
        content = content[len(UTF8_BOM):]

    text = content.decode('utf-8')
    # Normaliser aussi les anciens retours CR isolés.
    text = text.replace('\r\n', '\n').replace('\r', '\n').replace('\n', '\r\n')
    normalized = UTF8_BOM + text.encode('utf-8')
    if original == normalized:
        return False

    filepath.write_bytes(normalized)
    return True


def powershell_files():
    files = []
    for directory, subdirectories, filenames in os.walk(ROOT):
        # Éviter de parcourir deux fois les dépendances avant de les filtrer.
        subdirectories[:] = [
            name for name in subdirectories
            if name.lower() not in {'node_modules', '.git', '.codex-backups', 'archives'}
        ]
        files.extend(
            Path(directory) / name for name in filenames
            if Path(name).suffix.lower() in {'.ps1', '.psm1'}
        )
    return sorted(files)


if __name__ == '__main__':
    changed = 0
    errors = 0
    files = powershell_files()
    for path in files:
        try:
            was_changed = fix_file(path)
        except (OSError, UnicodeError) as error:
            errors += 1
            print(f'{path.relative_to(ROOT)}: ERREUR — {error}', file=sys.stderr)
            continue
        changed += int(was_changed)
        state = 'corrigé' if was_changed else 'déjà conforme'
        print(f'{path.relative_to(ROOT)}: {state}')
    print(f'{len(files)} fichier(s) examiné(s), {changed} modifié(s), {errors} erreur(s)')
    sys.exit(1 if errors else 0)
