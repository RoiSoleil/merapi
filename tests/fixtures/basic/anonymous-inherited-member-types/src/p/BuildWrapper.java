package p;

abstract class BuildWrapper {
    interface Environment {
        String name();
    }

    abstract Environment setUp();
}
