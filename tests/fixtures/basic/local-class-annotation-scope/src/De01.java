import java.lang.annotation.*;
public class De01 { @Retention(RetentionPolicy.RUNTIME) @interface An { int v() default 0; } static class S { static final int X = 7; } static class U extends S { int m() { final int X = 1; @An(v = X) enum R { A } return R.class.getAnnotation(An.class).v(); } } public static void main(String[] a) { System.out.println(new U().m()); } }
