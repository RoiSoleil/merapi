package org.merapi.it.app;

public final class MainCheck {
    private MainCheck() {
    }

    public static void main(String[] args) {
        String result = Main.run();
        if (!result.equals("4.50 Ada REGULAR 3 {REGULAR=1} customer Ada")) {
            throw new AssertionError(result);
        }
        System.out.println("ok " + result);
    }
}
