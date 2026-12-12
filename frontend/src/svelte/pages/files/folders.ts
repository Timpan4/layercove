import type { LibraryFolderTree } from '../../../api/client';

interface FolderOption {
  folder: LibraryFolderTree;
  depth: number;
}

// Preserve the parent's order and depth in flat folder pickers. MakerWorld
// only accepts writable destinations, including for nested external folders.
export function folderOptions(folders: LibraryFolderTree[], writableOnly = false): FolderOption[] {
  const options: FolderOption[] = [];
  function visit(level: LibraryFolderTree[], depth: number) {
    for (const folder of level) {
      if (writableOnly && folder.is_external && folder.external_readonly) continue;
      options.push({ folder, depth });
      visit(folder.children ?? [], depth + 1);
    }
  }
  visit(folders, 0);
  return options;
}
