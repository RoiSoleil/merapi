package org.merapi.bridge;

import java.util.HashMap;
import java.util.Map;

public final class BridgeLoader extends ClassLoader {
    private final Map<String, byte[]> classes = new HashMap<>();

    public BridgeLoader(ClassLoader parent, String[] names, byte[][] bytes) {
        super("merapi-bridge", parent);
        for (int i = 0; i < names.length; i++) {
            classes.put(names[i], bytes[i]);
        }
    }

    @Override
    protected Class<?> findClass(String name) throws ClassNotFoundException {
        byte[] bytes;
        synchronized (classes) {
            bytes = classes.remove(name);
        }
        if (bytes == null) {
            throw new ClassNotFoundException(name);
        }
        return defineClass(name, bytes, 0, bytes.length);
    }
}
