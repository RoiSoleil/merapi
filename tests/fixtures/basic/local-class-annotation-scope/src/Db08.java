class Db08 { @interface An { int v() default 0; } final int c = 1; static final int s = 2; static <@An(v = s) Q> void f() {} }
