interface CI1 {
    default int m(String s) {
        return 0;
    }
}

interface CI2 {
    default int m(String s) {
        return 1;
    }
}

class HClash implements CI2, CI1 {}
