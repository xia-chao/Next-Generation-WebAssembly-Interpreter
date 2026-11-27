/*!
跨领域实例集成与垃圾回收边界的独立验证装配。
*/
#[cfg(test)]
#[path = "integration/tests.rs"]
mod integration;

#[cfg(test)]
#[path = "gc_bounds/tests.rs"]
mod gc_bounds;
