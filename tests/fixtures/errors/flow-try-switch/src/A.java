public class A {
    int allReturn(int k) {
        switch (k) {
            case 1:
                return 1;
            default:
                return 2;
        }
    }

    int noDefault(int k) {
        switch (k) {
            case 1:
                return 1;
        }
    }

    int tryReturns() {
        try {
            return 1;
        } catch (RuntimeException e) {
            return 2;
        }
    }

    void afterTry() {
        try {
            return;
        } finally {
            System.out.println();
        }
        System.out.println("dead");
    }

    @SuppressWarnings("finally")
    int finallyThrows() {
        try {
            return 1;
        } finally {
            throw new RuntimeException();
        }
        int x = 1;
    }

    void switchBreak(int k) {
        switch (k) {
            case 1:
                break;
                System.out.println("dead");
            case 2:
                System.out.println("alive");
        }
    }

    int ruleSwitch(int k) {
        switch (k) {
            case 1 -> {
                return 1;
            }
            default -> throw new IllegalStateException();
        }
    }

    int ruleSwitch2(int k) {
        switch (k) {
            case 1 -> {
                return 1;
            }
            default -> System.out.println();
        }
    }

    int tryDa() {
        final int x;
        try {
            x = 1;
        } catch (RuntimeException e) {
            x = 2;
        }
        return x;
    }

    int finallyDa() {
        int y;
        try {
            y = 1;
        } finally {
            y = 2;
        }
        return y;
    }

    void syncDead(Object o) {
        synchronized (o) {
            return;
        }
        System.out.println();
    }

    int loopInTry() {
        while (true) {
            try {
                break;
            } finally {
                System.out.println();
            }
        }
        return 1;
    }
}
