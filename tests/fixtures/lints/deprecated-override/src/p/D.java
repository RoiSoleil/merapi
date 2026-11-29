package p;

import java.nio.file.Path;

interface Manager {
    @Deprecated
    Path root();

    @Deprecated(forRemoval = true)
    void gone();

    void plain();
}

abstract class Base implements Manager {
    @Deprecated
    void old() {
    }

    void args(String... values) {
    }

    void array(String[] values) {
    }
}

class Impl extends Base {
    public Path root() {
        return null;
    }

    public void gone() {
    }

    public void plain() {
    }

    void old() {
    }

    void args(String[] values) {
    }

    void array(String... values) {
    }
}

class Deeper extends Impl {
    void old() {
    }

    public Path root() {
        return null;
    }
}

class Quiet extends Base {
    @Deprecated
    public Path root() {
        return null;
    }

    @Deprecated
    public void gone() {
    }

    public void plain() {
    }

    @SuppressWarnings("deprecation")
    void old() {
    }
}

class Outer {
    @Deprecated
    void legacy() {
    }

    class Inner extends Outer {
        void legacy() {
        }
    }
}

class Inherits extends Impl implements Manager {
}
