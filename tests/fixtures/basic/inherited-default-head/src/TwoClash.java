interface TI1 {
    default int n(String s) {
        return 0;
    }
}

interface TI2 {
    default int n(String s) {
        return 1;
    }
}

interface TK1 {
    default int k(String s) {
        return 0;
    }
}

interface TK2 {
    default int k(String s) {
        return 1;
    }
}

class TTwo implements TI1, TI2, TK1, TK2 {}
