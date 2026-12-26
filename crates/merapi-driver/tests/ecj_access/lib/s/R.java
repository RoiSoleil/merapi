package s; public record R(int x, String y) { public R(int a) { this(a, ""); } public void own() { } public static final R Z = null; }
