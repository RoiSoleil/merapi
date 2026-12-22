import java.io.FileNotFoundException;
import java.io.IOException;

interface Reader {
    void read() throws IOException;
}

interface Source<E extends Exception> {
    void read() throws E;
}

class Base<E extends Exception> {
    public void read() throws E {
    }
}

class Wider extends Base<Exception> implements Reader {
}

class Bounds<T extends Base<Exception> & Reader, U extends Base<IOException> & Source<FileNotFoundException>, V extends Base & Reader> {
}
