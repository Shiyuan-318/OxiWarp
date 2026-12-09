use crate::compiler::instruction::{CompiledValue, Instruction, MathOp};
use crate::value::Value;

pub fn constant_fold(instructions: &mut Vec<Instruction>) {
    for instr in instructions.iter_mut() {
        fold_instruction(instr);
    }
}

fn fold_instruction(instr: &mut Instruction) {
    match instr {
        Instruction::OperatorAdd { left, right } => {
            if let (Some(l), Some(r)) = (eval_const(left), eval_const(right)) {
                *left = CompiledValue::Constant(l.add(&r));
                *right = CompiledValue::Constant(Value::Number(0.0));
            }
        }
        Instruction::OperatorSubtract { left, right } => {
            if let (Some(l), Some(r)) = (eval_const(left), eval_const(right)) {
                *left = CompiledValue::Constant(l.subtract(&r));
                *right = CompiledValue::Constant(Value::Number(0.0));
            }
        }
        Instruction::OperatorMultiply { left, right } => {
            if let (Some(l), Some(r)) = (eval_const(left), eval_const(right)) {
                *left = CompiledValue::Constant(l.multiply(&r));
                *right = CompiledValue::Constant(Value::Number(1.0));
            }
        }
        Instruction::OperatorDivide { left, right } => {
            if let (Some(l), Some(r)) = (eval_const(left), eval_const(right)) {
                *left = CompiledValue::Constant(l.divide(&r));
                *right = CompiledValue::Constant(Value::Number(1.0));
            }
        }
        Instruction::OperatorModulo { left, right } => {
            if let (Some(l), Some(r)) = (eval_const(left), eval_const(right)) {
                *left = CompiledValue::Constant(l.modulo(&r));
                *right = CompiledValue::Constant(Value::Number(1.0));
            }
        }
        Instruction::OperatorJoin { left, right } => {
            if let (Some(l), Some(r)) = (eval_const(left), eval_const(right)) {
                *left = CompiledValue::Constant(Value::String(format!("{}{}", l.to_scratch_string(), r.to_scratch_string())));
                *right = CompiledValue::Constant(Value::String(String::new()));
            }
        }
        Instruction::OperatorNot { operand } => {
            if let Some(v) = eval_const(operand) {
                *operand = CompiledValue::Constant(Value::Bool(!v.to_bool()));
            }
        }
        Instruction::OperatorRound { number } => {
            if let Some(v) = eval_const(number) {
                *number = CompiledValue::Constant(Value::Number(v.to_f64().round()));
            }
        }
        Instruction::OperatorMathOp { op, number } => {
            if let Some(v) = eval_const(number) {
                let result = match op {
                    MathOp::Abs => v.to_f64().abs(),
                    MathOp::Floor => v.to_f64().floor(),
                    MathOp::Ceiling => v.to_f64().ceil(),
                    MathOp::Sqrt => v.to_f64().sqrt(),
                    MathOp::Sin => v.to_f64().to_radians().sin(),
                    MathOp::Cos => v.to_f64().to_radians().cos(),
                    MathOp::Tan => v.to_f64().to_radians().tan(),
                    MathOp::Asin => v.to_f64().asin().to_degrees(),
                    MathOp::Acos => v.to_f64().acos().to_degrees(),
                    MathOp::Atan => v.to_f64().atan().to_degrees(),
                    MathOp::Ln => v.to_f64().ln(),
                    MathOp::Log => v.to_f64().log10(),
                    MathOp::EPower => v.to_f64().exp(),
                    MathOp::TenPower => 10f64.powf(v.to_f64()),
                };
                *number = CompiledValue::Constant(Value::Number(result));
            }
        }
        Instruction::ControlRepeat { body, .. } => {
            constant_fold(body);
        }
        Instruction::ControlForever { body } => {
            constant_fold(body);
        }
        Instruction::ControlIf { body, .. } => {
            constant_fold(body);
        }
        Instruction::ControlIfElse { if_body, else_body, .. } => {
            constant_fold(if_body);
            constant_fold(else_body);
        }
        Instruction::ControlRepeatUntil { body, .. } => {
            constant_fold(body);
        }
        Instruction::ControlRepeatWhile { body, .. } => {
            constant_fold(body);
        }
        Instruction::ControlForEach { body, .. } => {
            constant_fold(body);
        }
        Instruction::ControlAllAtOnce { body } => {
            constant_fold(body);
        }
        Instruction::ProcedureCall { body, .. } => {
            constant_fold(body);
        }
        _ => {}
    }
}

fn eval_const(cv: &CompiledValue) -> Option<Value> {
    match cv {
        CompiledValue::Constant(v) => Some(v.clone()),
        _ => None,
    }
}
