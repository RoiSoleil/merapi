class A {
    private static class Hidden {}

    private class HiddenNS {}
}

class B {
    A.Hidden h;
    A.HiddenNS i;
}
