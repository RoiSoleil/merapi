class Dc04 { @interface An { int v() default 0; } final int c = 1; Runnable r = () -> { @An(v = c) enum P {} }; }
