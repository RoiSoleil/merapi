record L2(int x, int y) {
    L2 {
        if (x < -100) {
            throw new IllegalArgumentException("x");
        }
    }
}
record L3(int x, int y) {
    L3 { if (x < -100) throw new IllegalArgumentException("x"); }
}
record L4(int x, int y) {
    L4 {
        if (x < -100)
            throw new IllegalArgumentException("x");
        else {
            y = 1;
        }
    }
}
record L5(int x) {
    L5 {
        while (x > 0) {
            x--;
        }
    }
}
record L6(int x) {
    L6 {
        try {
            x++;
        } finally {
            x--;
        }
    }
}
record L7(int x, int y) {
    L7 {
        x = 1;
    }
}
record L8(int x, int y) {
    L8 {
        System.out.println(
            x);
        if (x > 1)
            x = 2;
    }
}
record L9(int x, int y) {
    L9 {
    }
}
