package org.merapi.bridge;

import java.io.IOException;
import java.net.URI;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import javax.tools.FileObject;
import javax.tools.ForwardingJavaFileManager;
import javax.tools.JavaFileManager;
import javax.tools.JavaFileObject;
import javax.tools.StandardJavaFileManager;

final class RecordingFileManager extends ForwardingJavaFileManager<StandardJavaFileManager> {
    final List<String> sources = new ArrayList<>();
    final List<String> classes = new ArrayList<>();
    final List<String> resources = new ArrayList<>();

    RecordingFileManager(StandardJavaFileManager delegate) {
        super(delegate);
    }

    private static String path(FileObject file) {
        URI uri = file.toUri();
        if ("file".equals(uri.getScheme())) {
            return Path.of(uri).toString();
        }
        return uri.toString();
    }

    private <F extends FileObject> F record(JavaFileObject.Kind kind, F file) {
        String path = path(file);
        switch (kind) {
            case SOURCE -> sources.add(path);
            case CLASS -> classes.add(path);
            default -> resources.add(path);
        }
        return file;
    }

    @Override
    public JavaFileObject getJavaFileForOutput(JavaFileManager.Location location, String className,
            JavaFileObject.Kind kind, FileObject sibling) throws IOException {
        return record(kind, super.getJavaFileForOutput(location, className, kind, sibling));
    }

    @Override
    public JavaFileObject getJavaFileForOutputForOriginatingFiles(JavaFileManager.Location location,
            String className, JavaFileObject.Kind kind, FileObject... originatingFiles) throws IOException {
        return record(kind, super.getJavaFileForOutputForOriginatingFiles(location, className, kind,
                originatingFiles));
    }

    @Override
    public FileObject getFileForOutput(JavaFileManager.Location location, String packageName,
            String relativeName, FileObject sibling) throws IOException {
        return record(JavaFileObject.Kind.OTHER,
                super.getFileForOutput(location, packageName, relativeName, sibling));
    }

    @Override
    public FileObject getFileForOutputForOriginatingFiles(JavaFileManager.Location location,
            String packageName, String relativeName, FileObject... originatingFiles) throws IOException {
        return record(JavaFileObject.Kind.OTHER, super.getFileForOutputForOriginatingFiles(location,
                packageName, relativeName, originatingFiles));
    }
}
