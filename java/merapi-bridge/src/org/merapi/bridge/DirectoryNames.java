package org.merapi.bridge;

import java.io.IOException;
import java.nio.file.DirectoryIteratorException;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.NoSuchFileException;
import java.nio.file.NotDirectoryException;
import java.nio.file.Path;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;

final class DirectoryNames {
    enum Presence { PRESENT, ABSENT, UNKNOWN }

    private record Names(Set<String> exact, Set<String> folded, boolean ascii) {}

    private static final Names NONE = new Names(Set.of(), Set.of(), true);
    private static final Names UNREADABLE = new Names(Set.of(), Set.of(), false);
    private final Map<Path, Map<String, Names>> roots = new HashMap<>();
    private boolean settled;

    synchronized void settle(boolean quiet) {
        roots.clear();
        settled = quiet;
    }

    synchronized void changed() {
        roots.clear();
    }

    synchronized Presence find(Path root, String relative) {
        if (!settled || relative.isEmpty() || !plain(relative)) {
            return Presence.UNKNOWN;
        }
        Map<String, Names> known = roots.computeIfAbsent(root, path -> new HashMap<>());
        int start = 0;
        while (true) {
            int slash = relative.indexOf('/', start);
            String name = slash < 0 ? relative.substring(start) : relative.substring(start, slash);
            String parent = start == 0 ? "" : relative.substring(0, start - 1);
            Names names = known.get(parent);
            if (names == null) {
                names = read(root, parent);
                known.put(parent, names);
            }
            if (!names.exact().contains(name)) {
                return names.ascii() && !names.folded().contains(fold(name)) ? Presence.ABSENT : Presence.UNKNOWN;
            }
            if (slash < 0) {
                return Presence.PRESENT;
            }
            start = slash + 1;
        }
    }

    private static Names read(Path root, String parent) {
        Set<String> exact = new HashSet<>();
        Set<String> folded = new HashSet<>();
        boolean ascii = true;
        try (DirectoryStream<Path> stream = Files.newDirectoryStream(parent.isEmpty() ? root : root.resolve(parent))) {
            for (Path path : stream) {
                String name = path.getFileName().toString();
                exact.add(name);
                folded.add(fold(name));
                ascii &= name.chars().allMatch(c -> c < 0x80);
            }
        } catch (NoSuchFileException | NotDirectoryException e) {
            return parent.isEmpty() ? UNREADABLE : NONE;
        } catch (IOException | DirectoryIteratorException | SecurityException e) {
            return UNREADABLE;
        }
        return new Names(exact, folded, ascii);
    }

    private static String fold(String name) {
        return name.toLowerCase(java.util.Locale.ROOT);
    }

    private static boolean plain(String relative) {
        boolean start = true;
        for (int i = 0; i < relative.length(); i++) {
            char c = relative.charAt(i);
            if (c == '/') {
                if (start) {
                    return false;
                }
                start = true;
            } else if (c >= 'a' && c <= 'z' || c >= 'A' && c <= 'Z' || c >= '0' && c <= '9' || c == '_' || c == '$') {
                start = false;
            } else {
                return false;
            }
        }
        return !start;
    }
}
