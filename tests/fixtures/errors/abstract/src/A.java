abstract class Base {
    abstract void run();
}

interface Job {
    void work(int x);
}

class Impl extends Base implements Job {
    void run() {}
}

public class A {
    void m() {
        new Base();
        new Job();
    }
}
