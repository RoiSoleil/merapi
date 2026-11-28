public class A {
    static final int K = 3;

    void m(int x, char c, String s, Integer boxed, byte b, int y) {
        switch (x) { case 1: case 1: break; default: default: }
        switch (c) { case 70000: break; case 'a': break; }
        switch (s) { case "a": case "a": break; case 1: break; }
        switch (x) { case y: break; }
        switch (x) { case "a": break; }
        switch (b) { case 200: break; case K: }
        switch (x) { case 1 -> {} case 2: break; }
        switch (boxed) { case 1: break; case 1: }
        switch (c) { case 'a': case 97: break; }
        switch (s) { case "x" + "y": case "xy": }
        String t = "t";
        switch (s) { case t: }
        switch (x) { case 1, 2, 1: }
        continue;
    }
}
