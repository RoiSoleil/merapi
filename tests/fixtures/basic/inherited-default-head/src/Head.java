interface HI0 {
    int m(String s);
}

interface HI1 extends HI0 {
    default int m(String s) {
        return 0;
    }
}

interface HI2 {
    default int m(String s) {
        return 1;
    }
}

class HHead implements HI2, HI1 {}
