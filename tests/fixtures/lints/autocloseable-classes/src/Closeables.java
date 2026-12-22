interface Closing extends AutoCloseable {
    void close() throws InterruptedException;
}

interface Inheriting extends AutoCloseable {
}

abstract class Partial implements Closing {
}

class Quiet implements Closing {
    public void close() {
    }
}

class Unrelated {
    public void close() throws InterruptedException {
    }
}

class Combined extends Unrelated implements Inheriting {
}

interface Contract {
    void close() throws InterruptedException;
}

abstract class Merged implements Contract, Inheriting {
}

class Uses {
    void uses() throws Exception {
        try (Combined combined = new Combined()) {
        }
    }
}
