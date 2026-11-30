package c;

import a.*;
import b.*;

public final class Provider {
    private volatile FileSystem theFileSystem;

    public FileSystem get(File f) {
        return theFileSystem;
    }
}
