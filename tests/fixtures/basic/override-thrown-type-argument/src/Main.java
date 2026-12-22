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
        System.out.println("read");
    }
}

class Derived<F extends IOException> extends Base<F> {
}

class Direct extends Base<IOException> implements Reader {
}

class Indirect extends Derived<FileNotFoundException> implements Reader, Source<IOException> {
}

public class Main {
    static <T extends Base<IOException> & Reader> void first(T t) throws IOException {
        t.read();
    }

    static <E extends IOException, T extends Base<E> & Reader & Source<E>> void second(T t) throws IOException {
        t.read();
    }

    static <T extends Derived<FileNotFoundException> & Source<IOException>> void third(T t) throws IOException {
        t.read();
    }

    public static void main(String[] args) throws IOException {
        first(new Direct());
        third(new Indirect());
        ((Base<IOException> & Reader) (Object) new Direct()).read();
    }
}
