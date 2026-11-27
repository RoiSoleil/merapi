class Base extends Missing {
}

class C implements Runnable, NotAnInterface {
    public void run() {}
}

final class F {}

class G extends F {}

class H extends Runnable {}

public class A {
    Unknown method(Other o) { return null; }
}
