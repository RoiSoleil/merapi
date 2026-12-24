package org.merapi.bridge;

import java.io.IOException;
import java.lang.reflect.Field;
import java.net.URI;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import javax.tools.FileObject;
import javax.tools.JavaFileObject;

final class RecordingFileManager {
    final List<String> sources = new ArrayList<>();
    final List<String> classes = new ArrayList<>();
    final List<String> resources = new ArrayList<>();
    private final Set<String> seen = new LinkedHashSet<>();
    String error;

    static String path(FileObject file) {
        URI uri = file.toUri();
        if (!"file".equals(uri.getScheme())) {
            return uri.toString();
        }
        Path path = Path.of(uri);
        String name = file.getName();
        try {
            if (!path.toString().equals(name) && Files.isSameFile(path, Path.of(name))) {
                return name;
            }
        } catch (IOException | RuntimeException e) {
        }
        return path.toString();
    }

    void scan(com.sun.tools.javac.util.Context context) {
        if (context == null) {
            return;
        }
        try {
            Object filer = com.sun.tools.javac.processing.JavacProcessingEnvironment.instance(context).getFiler();
            Field history = filer.getClass().getDeclaredField("fileObjectHistory");
            history.setAccessible(true);
            Set<?> files = (Set<?>) history.get(filer);
            List<Object> copy;
            synchronized (files) {
                copy = new ArrayList<>(files);
            }
            for (Object o : copy) {
                FileObject file = (FileObject) o;
                String path = path(file);
                if (!seen.add(path)) {
                    continue;
                }
                JavaFileObject.Kind kind = file instanceof JavaFileObject j ? j.getKind() : JavaFileObject.Kind.OTHER;
                switch (kind) {
                    case SOURCE -> sources.add(path);
                    case CLASS -> classes.add(path);
                    default -> resources.add(path);
                }
            }
        } catch (ReflectiveOperationException | RuntimeException e) {
            error = e.toString();
        }
    }
}
