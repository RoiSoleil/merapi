package b;

import a.A;
import a.Task;

class B extends A implements Task {
}

interface Stopper {
    void stop();
}

class C extends A implements Stopper {
}

abstract class Mid extends A {
}

class D extends Mid implements Task {
}
